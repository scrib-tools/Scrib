//! The mouse on the player's body, over the real install: what is under it, where the body is, and a whole drag.

use bevy::ecs::system::SystemState;
use bevy::picking::backend::HitData;
use bevy::ui_widgets::Activate;
use bevy::picking::events::{Pointer, PointerDrag, PointerDragEnd, PointerOver, PointerPress, PointerRelease};
use bevy::picking::pointer::{Location, PointerAction, PointerButton, PointerId, PointerInput};
use bevy::prelude::*;
use sf_character::Readiness;
use sf_character_bevy::{Character, CharacterBody, CharacterReadiness, RoleLayers, StagePick};
use sf_records::RecordId;
use crate::dialogue::Rpg;
use sf_stage_bevy::StageAsk;
use sf_ui_bevy::{ScreenStackRes, SfUiPlugin, UiRegistryRes, UiTextPlugin};
use sf_tunables_bevy::{SetBy, Tunables, Value};
use sf_ui_screens::{InventoryScreen, SfScreensPlugin, WearParts, WearStage};

use super::headless_tests::app_with;
use super::*;

pub(super) struct Open {
    pub(super) app: App,
    pub(super) body: Entity,
    pub(super) screen: Entity,
    pub(super) stage: Entity,
}

impl Open {
    pub(super) fn until(&mut self, what: &str, mut done: impl FnMut(&World) -> bool) {
        for _ in 0..3000 {
            self.app.update();
            if done(self.app.world()) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        panic!("never: {what}");
    }

    /// The body is dressed as the loadout says and its triangles are there.
    pub(super) fn dressed(&mut self) {
        (0..4).for_each(|_| self.app.update());
        let body = self.body;
        self.until("the body is prepared", |w| {
            w.get::<StagePick>(body).is_some_and(|p| p.prepared_ms().is_some()) && w.get::<sf_character_bevy::CharacterBuild>(body).is_none()
        });
    }

    /// The item drawn at `at` of the stage, and the places the body covers.
    pub(super) fn seen(&mut self, at: Vec2) -> (Option<String>, Vec<Rect>) {
        let world = self.app.world_mut();
        let mut state = SystemState::<StageAsk>::new(world);
        let ask = state.get(world).unwrap();
        let seen = ask.look(self.stage).expect("on the stage");
        (seen.item_at(at).map(|o| mw_actors::wearable_item(&o).as_str().to_owned()), seen.area(8.0 / 9.0))
    }

    /// Where a bone is on the stage, 0 to 1.
    pub(super) fn bone(&mut self, name: &str) -> Vec2 {
        let world = self.app.world_mut();
        let mut state = SystemState::<BodyBones>::new(world);
        let at = state.get(world).unwrap().find(name).unwrap();
        self.point(at)
    }

    /// Where a point of body space (x to the body's right) is on the stage, 0 to 1.
    pub(super) fn point(&self, at: Vec3) -> Vec2 {
        let world = self.app.world();
        let view = world.get::<StageView>(self.stage).unwrap();
        let engine = |v: Vec3| v * Vec3::new(-1.0, 1.0, 1.0);
        let camera = Transform::from_translation(engine(view.shot.eye)).looking_at(engine(view.shot.aim), Vec3::Y);
        let p = camera.compute_affine().inverse().transform_point3(engine(at));
        let size = world.get::<ComputedNode>(self.stage).unwrap().size() * view_frame();
        let half = (view_fov(world, self.stage).to_radians() * 0.5).tan() * -p.z;
        Vec2::new(0.5 + p.x / (2.0 * half * size.x / size.y), 0.5 - p.y / (2.0 * half)) * view_frame()
    }

    pub(super) fn pixels(&self, at: Vec2) -> Vec2 {
        let (node, place) = (self.app.world().get::<ComputedNode>(self.stage).unwrap(), self.app.world().get::<UiGlobalTransform>(self.stage).unwrap());
        (place.translation + (at - 0.5) * node.size()) * node.inverse_scale_factor()
    }

    /// Presses the mouse at a place of the stage, drags it to another and lets go.
    pub(super) fn drag(&mut self, from: Vec2, to: Vec2) {
        let (stage, from, to) = (self.stage, self.pixels(from), self.pixels(to));
        let target = bevy::camera::NormalizedRenderTarget::None { width: 1280, height: 720 };
        let button = PointerButton::Primary;
        let hit = HitData::new(stage, 0.0, None, None);
        let at = |position| Pointer::new(PointerId::Mouse, Location { target: target.clone(), position });
        self.app.world_mut().trigger(PointerPress { entity: stage, pointer: at(from), hit, button, count: 1 });
        self.app.update();
        self.app.world_mut().trigger(PointerDrag { entity: stage, pointer: at(to), button, distance: to - from, delta: to - from });
        self.app.update();
        self.app.world_mut().trigger(PointerDragEnd { entity: stage, pointer: at(to), button, distance: to - from });
        self.app.update();
    }

    /// What the mouse does at a place of the screen, as the window's messages say it: picking finds the node under it.
    pub(super) fn mouse(&mut self, position: Vec2, action: PointerAction) {
        let world = self.app.world_mut();
        let target = world.query_filtered::<&bevy::camera::RenderTarget, With<IsDefaultUiCamera>>().single(world).unwrap().normalize(None).unwrap();
        world.write_message(PointerInput::new(PointerId::Mouse, Location { target, position }, action));
        self.app.update();
    }

    /// The mouse goes to `from`, takes hold and moves to `to` in one move; then `frames` frames with the button down.
    pub(super) fn mouse_drag(&mut self, from: Vec2, to: Vec2, frames: usize) {
        self.mouse_down(from);
        self.mouse_on(from, to, frames);
    }

    pub(super) fn mouse_down(&mut self, at: Vec2) {
        self.mouse(at, PointerAction::Move { delta: Vec2::ZERO });
        self.mouse(at, PointerAction::Press(PointerButton::Primary));
    }

    pub(super) fn mouse_on(&mut self, from: Vec2, to: Vec2, frames: usize) {
        self.mouse(to, PointerAction::Move { delta: to - from });
        (1..frames).for_each(|_| self.app.update());
    }

    pub(super) fn mouse_up(&mut self, at: Vec2) {
        self.mouse(at, PointerAction::Release(PointerButton::Primary));
        (0..3).for_each(|_| self.app.update());
    }

    /// The view is closed and opened again: the first frame its list is there, its body not yet prepared.
    pub(super) fn reopened(&mut self) {
        let old = self.screen;
        self.app.world_mut().despawn(old);
        (0..6).for_each(|_| self.app.update());
        assert!(self.app.world().get::<StagePick>(self.body).is_none(), "nothing is kept once the view is closed");
        self.screen = show(&mut self.app);
        self.app.world_mut().resource_mut::<Rpg>().set_changed(); // the game opens the view with its rows
        let screen = self.screen;
        self.until("the view has its stage", |w| w.get::<WearStage>(screen).is_some());
        self.stage = self.app.world().get::<WearStage>(screen).unwrap().stage;
    }

    /// What the body wears is to be prepared again, as on a machine that is not done when the list can be clicked.
    pub(super) fn unprepare(&mut self) {
        self.app.world_mut().entity_mut(self.body).remove::<StagePick>();
    }

    pub(super) fn prepared(&self) -> bool {
        self.app.world().get::<StagePick>(self.body).is_some_and(|p| p.prepared_ms().is_some())
    }

    pub(super) fn rules() -> mw_rpg::MwEquipRules {
        mw_rpg::MwEquipRules::from_records(&mw_testkit::game().unwrap().db)
    }

    /// The player's stack of `item`.
    pub(super) fn stack(&self, item: &str) -> sf_rpg::StackId {
        self.app.world().resource::<Rpg>().state.pc.loadout.inventory().stacks().iter().find(|s| s.item.as_str() == item).unwrap_or_else(|| panic!("{item} in the bag")).id
    }

    /// `item` is on the player in any place, the hands too.
    pub(super) fn on(&self, item: &str) -> bool {
        let loadout = &self.app.world().resource::<Rpg>().state.pc.loadout;
        loadout.equipped().any(|(_, stack)| loadout.inventory().get(stack).is_some_and(|s| s.item.as_str() == item))
    }

    pub(super) fn wear(&mut self, item: &str) {
        let (stack, rules) = (self.stack(item), Self::rules());
        rules.equip(&mut self.app.world_mut().resource_mut::<Rpg>().state.pc.loadout, stack).unwrap();
        self.dressed();
    }

    /// The place on the screen (logical pixels) of the centre of `entity`.
    pub(super) fn middle(&self, entity: Entity) -> Vec2 {
        let (node, place) = (self.app.world().get::<ComputedNode>(entity).unwrap(), self.app.world().get::<UiGlobalTransform>(entity).unwrap());
        place.translation * node.inverse_scale_factor()
    }

    pub(super) fn pointer(at: Vec2) -> Pointer {
        Pointer::new(PointerId::Mouse, Location { target: bevy::camera::NormalizedRenderTarget::None { width: 1280, height: 720 }, position: at })
    }

    /// The list's cell of the bag's stack of `item` (the "All" entry has it in its window).
    pub(super) fn cell(&mut self, item: &str) -> Entity {
        let (stack, screen) = (self.stack(item), self.screen);
        let mut found = None;
        self.until("the item's cell is in the list", |w| {
            found = w.get::<WearParts>(screen).and_then(|p| p.cell_of(stack));
            found.is_some()
        });
        found.unwrap()
    }

    pub(super) fn hover(&mut self, entity: Entity) {
        let hit = HitData::new(entity, 0.0, None, None);
        let pointer = Self::pointer(self.middle(entity));
        self.app.world_mut().trigger(PointerOver { entity, pointer, hit });
        self.app.update();
    }

    /// The press on a list cell, a move of the pointer to `to` (pixels), the pointer there for a few frames; the button is still down.
    pub(super) fn pick_up(&mut self, cell: Entity, to: Vec2) {
        let (from, hit, button) = (self.middle(cell), HitData::new(cell, 0.0, None, None), PointerButton::Primary);
        self.app.world_mut().trigger(PointerPress { entity: cell, pointer: Self::pointer(from), hit, button, count: 1 });
        self.app.update();
        self.carry(cell, from, to);
    }

    pub(super) fn carry(&mut self, cell: Entity, from: Vec2, to: Vec2) {
        let button = PointerButton::Primary;
        self.app.world_mut().trigger(PointerDrag { entity: cell, pointer: Self::pointer(to), button, distance: to - from, delta: to - from });
        (0..12).for_each(|_| { self.app.update(); std::thread::sleep(std::time::Duration::from_millis(4)); });
    }

    pub(super) fn let_go(&mut self, cell: Entity, from: Vec2, to: Vec2) {
        let (hit, button) = (HitData::new(cell, 0.0, None, None), PointerButton::Primary);
        self.app.world_mut().trigger(PointerRelease { entity: cell, pointer: Self::pointer(to), hit, button });
        self.app.world_mut().trigger(PointerDragEnd { entity: cell, pointer: Self::pointer(to), button, distance: to - from });
        (0..3).for_each(|_| self.app.update());
    }

    /// The stage's glow strength factor now.
    pub(super) fn glow(&self) -> f32 {
        self.app.world().get::<StageView>(self.stage).unwrap().glow_scale.x
    }

    pub(super) fn dragged(&self) -> Option<sf_rpg::StackId> {
        self.app.world().get::<InventoryScreen>(self.screen).unwrap().dragged()
    }

    pub(super) fn set(&mut self, name: &str, value: f64) {
        let mut tunables = self.app.world_mut().resource_mut::<Tunables>();
        let id = tunables.id(name).unwrap_or_else(|| panic!("{name} is declared"));
        tunables.set_noted(id, Value::Float(value), SetBy::Console, None).unwrap();
        (0..3).for_each(|_| self.app.update());
    }

    /// The camera has come to rest on what the screen asks for: a second of frames.
    pub(super) fn settled(&mut self) {
        for _ in 0..300 {
            self.app.update();
            std::thread::sleep(std::time::Duration::from_millis(4));
        }
    }

    pub(super) fn worn(&self) -> Vec<String> {
        mw_rpg::worn_items(&self.app.world().resource::<Rpg>().state.pc.loadout).iter().map(|i| i.as_str().to_owned()).collect()
    }
}

fn view_frame() -> Vec2 {
    Vec2::new(1.0 / STAGE_SHARE, 1.0)
}

fn view_fov(world: &World, stage: Entity) -> f32 {
    world.get::<StageView>(stage).unwrap().shot.fov_deg
}

/// The game's inventory, open on the player in a cuirass over a shirt with a drawn dagger.
fn open() -> Option<Open> {
    open_with(&[])
}

pub(super) fn show(app: &mut App) -> Entity {
    let data = crate::inventory_ui::inventory_data(&mw_testkit::game().unwrap().db);
    let view = sf_ui_inventory::InventoryView::new(sf_rpg::Holder::Player(sf_rpg::PlayerId::HOST), data.tabs.clone(), 1.0, 1.0);
    let screen = InventoryScreen::new(view).with_layout(InventoryLayout::Wear).with_data(data, 0);
    app.world_mut().spawn((sf_ui_bevy::UiScreenRoot("inventory".into()), screen)).id()
}

/// The same, with `more` in the bag, not worn.
fn open_with(more: &[&str]) -> Option<Open> {
    open_as(more, Readiness::Drawn, RoleLayers::world())
}

/// The same, the weapon out or put away, seen as `layers` say (first or third person).
pub(super) fn open_as(more: &[&str], readiness: Readiness, layers: RoleLayers) -> Option<Open> {
    let (game, mut app) = (mw_testkit::game()?, app_with(mw_physics::ClothMode::Authored)?);
    let mut rpg = Rpg::new(game.db.clone()).expect("the RPG host");
    let rules = mw_rpg::MwEquipRules::from_records(&game.db);
    for item in ["common_shirt_01", "common_pants_01", "iron_cuirass", "iron dagger"] {
        let stack = rpg.state.pc.loadout.add(RecordId::new(item), 1, sf_rpg::Attrs::new()).unwrap();
        rules.equip(&mut rpg.state.pc.loadout, stack).unwrap();
    }
    for item in more {
        rpg.state.pc.loadout.add(RecordId::new(item), 1, sf_rpg::Attrs::new()).unwrap();
    }
    app.add_plugins((bevy_enhanced_input::prelude::EnhancedInputPlugin, SfUiPlugin, UiTextPlugin, SfScreensPlugin));
    app.insert_resource(rpg).insert_resource(UiRegistryRes(mw_boot_bevy::ui_screens::screens())).init_resource::<crate::inventory_ui::PcSlots>();
    crate::item_use::add(&mut app);
    crate::inventory_ui::bind_camera_settings(&mut app);
    app.add_systems(Update, crate::inventory_ui::sync_open.before(ScreenSystems::Sync));
    add(&mut app);
    app.finish();
    app.cleanup();
    let target = app.world_mut().resource_mut::<Assets<Image>>().add(Image::new_target_texture(1280, 720, bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb, None));
    app.world_mut().spawn((Camera2d, IsDefaultUiCamera, bevy::camera::RenderTarget::Image(target.into())));
    let dressed = Character::record("NPC_", RecordId::new("player"));
    let body = app.world_mut().spawn((dressed, PlayerAvatar, CharacterReadiness(readiness), layers, Transform::from_xyz(4.0, 2.0, -3.0), Visibility::Inherited)).id();
    let screen = show(&mut app);
    app.world_mut().resource_scope(|w, mut stack: Mut<ScreenStackRes>| stack.0.push(&w.resource::<UiRegistryRes>().0, "inventory").map(|_| ())).unwrap();
    let mut open = Open { app, body, screen, stage: Entity::PLACEHOLDER };
    open.until("the body is built and the view has its stage", |w| w.get::<CharacterBody>(body).is_some() && w.get::<WearStage>(screen).is_some());
    open.stage = open.app.world().get::<WearStage>(screen).unwrap().stage;
    open.dressed();
    Some(open)
}

/// The chest gives the cuirass, the hand's dagger the dagger, the floor beside the body nothing; a small move on the body and
/// a drop on it leave the cuirass on, a drop beside it takes it off, and then the chest gives the shirt. Closed, nothing is
/// kept.
#[test]
fn real_install_a_piece_is_dragged_off_the_body() {
    let Some(mut open) = open() else { return };
    let chest = open.bone("Bip01 Spine2");
    let (on_chest, area) = open.seen(chest);
    println!("chest at {chest}: {on_chest:?}; the body covers {} runs; preparation {:?} ms", area.len(), open.app.world().get::<StagePick>(open.body).unwrap().prepared_ms());
    assert_eq!(on_chest.as_deref(), Some("iron_cuirass"));
    let beside = Vec2::new(chest.x + 0.45, 0.15);
    assert!(!area.iter().any(|r| r.contains(beside)) && area.iter().any(|r| r.contains(chest)));
    assert_eq!(open.seen(beside).0, None, "beside the body");
    // What is seen somewhere in the whole picture: the dagger in the hand among it.
    let grid: Vec<Vec2> = area.iter().map(Rect::center).collect();
    let mut found: Vec<String> = grid.iter().filter_map(|p| open.seen(*p).0).collect();
    found.sort();
    found.dedup();
    println!("on the body: {found:?}");
    assert!(found.iter().any(|i| i == "iron dagger"), "{found:?}");

    // What a press costs: the question alone.
    let times: Vec<f32> = (0..20).map(|_| { let t = std::time::Instant::now(); open.seen(chest); t.elapsed().as_secs_f32() * 1000.0 }).collect();
    println!("a press: {:.2} ms (median of 20)", { let mut t = times; t.sort_by(f32::total_cmp); t[10] });

    let worn = open.worn();
    open.drag(chest, chest + Vec2::new(0.02, 0.02));
    assert_eq!(open.worn(), worn, "back on the body");
    open.drag(beside, chest);
    assert_eq!(open.worn(), worn, "nothing to take hold of beside it");
    open.drag(chest, beside);
    assert!(!open.worn().iter().any(|i| i == "iron_cuirass"), "{:?}", open.worn());
    open.dressed();
    let chest = open.bone("Bip01 Spine2");
    assert_eq!(open.seen(chest).0.as_deref(), Some("common_shirt_01"), "what was under it");

    let (screen, body) = (open.screen, open.body);
    open.app.world_mut().despawn(screen);
    (0..6).for_each(|_| open.app.update());
    assert!(open.app.world().get::<StagePick>(body).is_none(), "nothing is kept once the view is closed");
}

/// 5a: an equip from the "All" list that the game's host really applies leaves every piece where it was in the list, and the
/// same click takes it off again.
#[test]
fn real_install_an_equip_from_the_all_list_leaves_the_pieces_place() {
    let Some(mut open) = open_with(&["iron_helmet", "iron boots", "netch_leather_boiled_helm"]) else { return };
    let list = |o: &Open| o.app.world().get::<InventoryScreen>(o.screen).unwrap().fitting().to_vec();
    let before = list(&open);
    let (helm, boots) = (open.stack("iron_helmet"), open.stack("iron boots"));
    assert!(before.contains(&helm) && before.contains(&boots) && open.app.world().get::<InventoryScreen>(open.screen).unwrap().on_all());
    for item in ["iron_helmet", "iron boots", "iron_helmet"] {
        let cell = open.cell(item);
        let was = open.on(item);
        open.hover(cell);
        open.app.world_mut().trigger(Activate { entity: cell });
        open.dressed();
        assert_eq!(open.on(item), !was, "{item}: the host applied the click");
        assert_eq!(list(&open), before, "{item}: no piece moved");
    }
}

/// `item` held in the left hand is picked off the body and put in the bag.
fn left_hand_piece_is_picked_off(item: &str) {
    let Some(mut open) = open_with(&[item]) else { return };
    open.wear(item);
    assert!(open.on(item));
    let (_, area) = open.seen(Vec2::ZERO);
    let points: Vec<Vec2> = area
        .iter()
        .flat_map(|r| (0..24_u8).flat_map(move |i| [0.25, 0.75].into_iter().map(move |y| r.min + (r.max - r.min) * Vec2::new((f32::from(i) + 0.5) / 24.0, y))))
        .collect();
    let at = points.iter().copied().find(|p| open.seen(*p).0.as_deref() == Some(item));
    let at = at.unwrap_or_else(|| panic!("{item} is drawn somewhere on the body ({} places tried)", points.len()));
    let beside = Vec2::new((at.x + 0.45).min(0.98), 0.1);
    open.drag(at, beside);
    assert!(!open.on(item), "{item} came off");
}

#[test]
fn real_install_a_shield_is_picked_off_the_body() {
    left_hand_piece_is_picked_off("iron_towershield");
}

#[test]
fn real_install_a_worn_light_is_picked_off_the_body() {
    left_hand_piece_is_picked_off("light_com_torch_01");
}

/// The camera on a slot: the piece of that slot is picked in the close-up, as on the whole body.
#[test]
fn real_install_a_piece_is_picked_at_a_slots_close_up() {
    let Some(mut open) = open() else { return };
    let (screen, world) = (open.screen, open.app.world());
    let cuirass = world.get::<InventoryScreen>(screen).unwrap().data.slots.iter().position(|(id, _)| id.as_str() == "cuirass").expect("the cuirass slot");
    let slot = world.get::<WearParts>(screen).unwrap().slot(cuirass).expect("its cell");
    open.hover(slot);
    open.settled();
    let aimed = open.app.world().get::<InventoryScreen>(screen).unwrap();
    assert!(aimed.wear_aimed() && aimed.wear_slot().is_some_and(|s| s.as_str() == "cuirass"), "the camera is on the cuirass slot");
    let whole = Vec2::new(0.5, 0.5);
    let chest = open.bone("Bip01 Spine2");
    assert_ne!(chest, whole);
    println!("close-up: chest at {chest}");
    assert_eq!(open.seen(chest).0.as_deref(), Some("iron_cuirass"), "the cuirass under the pointer in the close-up");
    let beside = Vec2::new(chest.x + 0.45, 0.05);
    assert_eq!(open.seen(beside).0, None);
    open.drag(chest, beside);
    assert!(!open.worn().iter().any(|i| i == "iron_cuirass"), "picked off in the close-up");
}

/// A piece dragged from the list onto the body: the glow rises while a drop would wear it and falls after, and the overrides of
/// the glow's strength and of the drag's start act.
#[test]
fn real_install_the_glow_follows_a_drop_on_the_body_and_the_overrides_act() {
    let Some(mut open) = open_with(&["iron_helmet", "common_shoes_01"]) else { return };
    let chest = open.bone("Bip01 Spine2");
    let on_body = open.pixels(chest);
    let near = |a: f32, b: f32| (a - b).abs() < 0.02 * b.abs().max(1.0);
    let base = open.glow();
    let (helm, cell) = (open.stack("iron_helmet"), open.cell("iron_helmet"));
    let from = open.middle(cell);
    open.pick_up(cell, on_body);
    assert_eq!(open.dragged(), Some(helm));
    let rise = open.glow() / base;
    println!("the glow over the body: x{rise:.2}");
    assert!(near(rise, 1.8), "a drop here would wear it: x{rise}");
    open.let_go(cell, from, on_body);
    assert!(open.on("iron_helmet"), "a drop on the body wears it");
    open.dressed();
    assert!(near(open.glow(), base), "after the drop the glow is as it was: {}", open.glow());
    // The glow's strength is a tunable.
    open.set("ui.inventory.body_takes_glow", 3.0);
    let shoes = open.cell("common_shoes_01");
    let from = open.middle(shoes);
    open.pick_up(shoes, on_body);
    assert!(near(open.glow() / base, 3.0), "x{}", open.glow() / base);
    open.let_go(shoes, from, from);
    // How far a press moves before it is a drag.
    let short = from + Vec2::new(20.0, 0.0);
    open.set("ui.inventory.drag_start_px", 40.0);
    open.pick_up(shoes, short);
    assert_eq!(open.dragged(), None, "20 px is no drag when it takes 40");
    open.let_go(shoes, from, short);
    open.set("ui.inventory.drag_start_px", 6.0);
    open.pick_up(shoes, short);
    assert!(open.dragged().is_some(), "20 px is a drag when it takes 6");
    open.let_go(shoes, from, from);
}

/// The whole side is the character's: beside the body the glow says so too, and the drop wears (owner 2026-12-16).
#[test]
fn real_install_a_drop_beside_the_body_wears_too() {
    let Some(mut open) = open_with(&["iron_helmet"]) else { return };
    let chest = open.bone("Bip01 Spine2");
    let beside = open.pixels(Vec2::new((chest.x + 0.45).min(0.98), 0.1));
    let (cell, base) = (open.cell("iron_helmet"), open.glow());
    let from = open.middle(cell);
    open.pick_up(cell, beside);
    open.settled();
    assert!(open.dragged().is_some());
    assert!(open.glow() > base * 1.5, "beside the body the glow says that it takes it ({} / {base})", open.glow());
    open.let_go(cell, from, beside);
    assert!(open.on("iron_helmet"), "a drop beside the body wears");
}

/// The whole chain, from the mouse's messages to what the player wears: a drop beside the body two frames after the drag
/// began wears the piece, and so does one on the body; back on the list it does not.
#[test]
fn real_install_the_mouse_drops_a_piece_beside_the_body_and_on_it() {
    let Some(mut open) = open_with(&["iron_helmet", "common_shoes_01"]) else { return };
    let chest = open.bone("Bip01 Spine2");
    let (on_body, beside) = (open.pixels(chest), open.pixels(Vec2::new((chest.x + 0.45).min(0.98), 0.1)));
    let places = ["iron_helmet", "common_shoes_01"].map(|item| {
        let cell = open.cell(item);
        (item, open.middle(cell))
    });
    let (helmet, shoes) = (places[0].1, places[1].1);
    open.mouse_drag(helmet, shoes, 2);
    assert!(open.dragged().is_some(), "the mouse took hold of the list's piece");
    open.mouse_up(shoes);
    assert!(!open.on("iron_helmet"), "back on the list");
    for ((item, from), to) in places.into_iter().zip([beside, on_body]) {
        open.mouse_drag(from, to, 2);
        open.mouse_up(to);
        assert!(open.on(item), "{item} dropped at {to}");
    }
}

/// The same when the drag begins in the first frame of the view, before what the body wears is prepared: an item of the list
/// is worn at once, and a press on the body is not lost for it.
#[test]
fn real_install_a_drag_from_the_first_frame_of_the_view_knows_the_body() {
    let Some(mut open) = open_with(&["iron_helmet", "common_shoes_01"]) else { return };
    let chest = open.bone("Bip01 Spine2");
    let (on_body, beside) = (open.pixels(chest), open.pixels(Vec2::new((chest.x + 0.45).min(0.98), 0.1)));
    let places = ["iron_helmet", "common_shoes_01"].map(|item| {
        let cell = open.cell(item);
        (item, open.middle(cell))
    });
    for ((item, from), (to, waits)) in places.into_iter().zip([(beside, false), (on_body, true)]) {
        open.reopened();
        let opened = std::time::Instant::now();
        let cell = open.cell(item);
        open.until("the list is laid out", |w| w.get::<UiGlobalTransform>(cell).is_some_and(|t| t.translation.distance(from) < 1.0));
        open.mouse_down(from);
        open.unprepare();
        open.mouse_on(from, to, 2);
        assert!(open.dragged().is_some(), "the mouse took hold of the list's piece");
        if !waits {
            assert!(!open.prepared(), "let go before the body is known");
        }
        if waits {
            open.until("the body is prepared", |w| w.iter_entities().any(|e| e.get::<StagePick>().is_some_and(|p| p.prepared_ms().is_some())));
            println!("the body is known {:.0} ms after the view opened", opened.elapsed().as_secs_f32() * 1000.0);
            (0..2).for_each(|_| open.app.update());
        }
        open.mouse_up(to);
        assert!(open.on(item), "{item} dropped at {to}, waited {waits}");
    }
    open.dressed();
    open.reopened();
    let cell = open.cell("iron_helmet");
    open.until("the view is laid out", |w| w.get::<ComputedNode>(cell).is_some_and(|n| n.size().x > 0.0));
    open.mouse(on_body, PointerAction::Move { delta: Vec2::ZERO });
    open.unprepare();
    open.mouse(on_body, PointerAction::Press(PointerButton::Primary));
    open.mouse_on(on_body, beside, 1);
    assert!(open.dragged().is_none(), "not known yet what was under the press");
    open.until("the piece under the press is known", |w| w.iter_entities().any(|e| e.get::<InventoryScreen>().is_some_and(|s| s.dragged().is_some())));
    open.mouse_up(beside);
    assert!(!open.worn().iter().any(|i| i == "iron_cuirass"), "{:?}", open.worn());
}
