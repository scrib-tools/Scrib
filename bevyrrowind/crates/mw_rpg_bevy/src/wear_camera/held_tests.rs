//! What the player holds on the Wear view's stage, over the real install, the view opened with the weapon put away (as the
//! game opens it): it is in the hand there, picked, changed and taken off, and the world's body keeps it put away. How it
//! looks is the owner's to judge. Run: `cargo test -p mw_rpg_bevy wear_camera::held_tests`.

#![allow(clippy::float_cmp)] // parameters are copied, not computed

use bevy::prelude::*;
use mw_graphs::Stance;
use mw_graphs::names::params;
use sf_anim_bevy::SkeletonBinding;
use sf_character::{Hand, Readiness};
use sf_character_bevy::{CharacterReadiness, HeldProp, HeldProps, RoleLayers, StageCopy, StageReadiness, ViewCopy};

use super::body_tests::{Open, open_as, show};
use super::*;
use crate::dialogue::Rpg;
use crate::stage_idle::StageIdles;

/// What the world shows of one entity of its body: what it hangs on, where, whether, on which layers.
type Seen = (Entity, Option<Entity>, Transform, Option<Visibility>, Option<bevy::camera::visibility::RenderLayers>);

impl Open {
    fn prop(&self, item: &str) -> Option<HeldProp> {
        self.app.world().get::<HeldProps>(self.body)?.props.iter().find(|p| p.item.item.as_str() == item).cloned()
    }

    /// The meshes of `item` that the stage draws, and where they are.
    fn drawn(&mut self, item: &str) -> Vec<GlobalTransform> {
        let Some(prop) = self.prop(item) else { return Vec::new() };
        let world = self.app.world_mut();
        let mut copies = world.query_filtered::<(&ViewCopy, &Visibility, &GlobalTransform), With<StageCopy>>();
        let its = |c: &ViewCopy| world.get::<ChildOf>(c.source).is_some_and(|p| p.parent() == prop.entity);
        copies.iter(world).filter(|(c, v, _)| **v != Visibility::Hidden && its(c)).map(|(_, _, at)| *at).collect()
    }

    fn double(&self) -> Entity {
        self.app.world().get::<StageDouble>(self.body).and_then(StageDouble::body).expect("a double")
    }

    fn param(&self, body: Entity, name: &str) -> f32 {
        let a = self.app.world().get::<Animator>(body).unwrap();
        a.instance.params.get(a.param(name).unwrap())[0]
    }

    fn world_body(&self) -> Entity {
        self.app.world().get::<CharacterBody>(self.body).unwrap().body
    }

    /// The held things and the meshes of the body in the world (its shadow is their layers), and what its graph is told.
    fn world_shows(&mut self) -> (Vec<Seen>, [f32; 2], Readiness) {
        let (body, rig) = (self.body, self.world_body());
        let told = [params::STANCE, params::TORCH].map(|p| self.param(rig, p));
        let world = self.app.world_mut();
        let held = world.get::<HeldProps>(body).unwrap().props.iter().map(|p| p.entity);
        let mut entities: Vec<Entity> = held.chain(world.get::<CharacterBody>(body).unwrap().meshes.iter().copied()).collect();
        let inside: Vec<Entity> = entities.iter().filter_map(|&e| world.get::<Children>(e)).flatten().copied().filter(|&e| world.get::<StageCopy>(e).is_none()).collect();
        entities.extend(inside);
        let seen = entities.into_iter().map(|e| {
            let on = world.get::<ChildOf>(e).map(ChildOf::parent);
            (e, on, *world.get::<Transform>(e).unwrap(), world.get::<Visibility>(e).copied(), world.get(e).cloned())
        });
        (seen.collect(), told, world.get::<CharacterReadiness>(body).unwrap().0)
    }

    fn playing(&self) -> Option<&str> {
        self.app.world().resource::<StageIdles>().playing().map(RecordId::as_str)
    }

    fn close(&mut self) {
        let screen = self.screen;
        self.app.world_mut().despawn(screen);
        (0..6).for_each(|_| self.app.update());
    }

    fn show_again(&mut self) {
        self.screen = show(&mut self.app);
        self.app.world_mut().resource_mut::<Rpg>().set_changed();
        let screen = self.screen;
        self.until("the view has its stage", |w| w.get::<WearStage>(screen).is_some());
        self.stage = self.app.world().get::<WearStage>(screen).unwrap().stage;
        self.dressed();
    }

    /// Metres from the nearest drawn mesh of `item` to the double's bone it is held by.
    fn hand_gap(&mut self, item: &str) -> f32 {
        let at = self.drawn(item);
        let world = self.app.world();
        let double = self.double();
        let bone = world.get::<SkeletonBinding>(double).unwrap().find(&world.get::<Animator>(double).unwrap().asset.skeleton, "Weapon Bone").unwrap();
        let hand = world.get::<GlobalTransform>(bone).unwrap().translation();
        at.iter().map(|g| g.translation().distance(hand)).fold(f32::MAX, f32::min)
    }

    /// A place of the stage where `item` is what the mouse takes hold of.
    fn hold_of(&mut self, item: &str) -> Vec2 {
        let (_, area) = self.seen(Vec2::ZERO);
        let points = area.iter().flat_map(|r| (0..24_u8).flat_map(move |i| [0.25, 0.75].map(move |y| r.min + (r.max - r.min) * Vec2::new((f32::from(i) + 0.5) / 24.0, y))));
        let points: Vec<Vec2> = points.collect();
        points.into_iter().find(|p| self.seen(*p).0.as_deref() == Some(item)).unwrap_or_else(|| panic!("the mouse finds the {item} on the body"))
    }

    /// Where the middle of `item` (of the box around its model) is on the stage, 0 to 1.
    fn middle_of(&mut self, item: &str) -> Vec2 {
        let model = self.prop(item).expect("held").item.model;
        let points = mw_actors::held::model_points_of(&mw_testkit::game().unwrap().vfs.read(&model).unwrap()).unwrap();
        let (low, high) = points.iter().fold((Vec3::MAX, Vec3::MIN), |(l, h), p| (l.min(*p), h.max(*p)));
        let at = self.drawn(item).first().expect("drawn").transform_point((low + high) * 0.5);
        let root = self.app.world().get::<GlobalTransform>(self.body).unwrap().affine().inverse();
        self.point(root.transform_point3(at) * Vec3::new(-1.0, 1.0, 1.0))
    }
}

/// In first and in third person: the dagger that is put away in the world is in the double's hand, with its stance; another
/// weapon shows as soon as it is on the body; dragged off, the body stands at ease. The world's body never changes for it.
#[test]
fn real_install_a_weapon_put_away_is_in_the_hand_on_the_stage() {
    for (who, layers) in [("first person", RoleLayers::first_person(true)), ("third person", RoleLayers::world())] {
        let Some(mut open) = open_as(&["iron longsword"], Readiness::Sheathed, layers) else { return };
        open.close();
        let before = open.world_shows();
        let put_away = before.0.iter().any(|s| s.0 == open.prop("iron dagger").unwrap().entity && s.3 == Some(Visibility::Hidden));
        assert!(put_away && before.1 == [0.0, 0.0] && before.2 == Readiness::Sheathed, "{who}: put away in the world");

        open.show_again();
        assert_eq!(open.world_shows(), before, "{who}: the world's body while the view is open");
        assert!(!open.drawn("iron dagger").is_empty(), "{who}: the dagger is on the stage");
        let off = open.hand_gap("iron dagger");
        println!("{who}: the dagger is {off:.3} m from the double's weapon bone");
        assert!(off < 0.05, "{who}: in the hand: {off}");
        assert_eq!((open.param(open.double(), params::STANCE), open.playing()), (Stance::OneHand.value(), Some("armed")), "{who}");
        open.hold_of("iron dagger");
        open.close();
        assert_eq!(open.world_shows(), before, "{who}: and after it");
        assert!(open.app.world().get::<StageReadiness>(open.body).is_none());

        // Another one: on the stage with the frame the body has it.
        open.show_again();
        let stack = open.stack("iron longsword");
        Open::rules().equip(&mut open.app.world_mut().resource_mut::<Rpg>().state.pc.loadout, stack).unwrap();
        let body = open.body;
        open.until("the body holds it", |w| w.get::<HeldProps>(body).is_some_and(|h| h.props.iter().any(|p| p.item.item.as_str() == "iron longsword")));
        let late = (0..10).find(|_| if open.drawn("iron longsword").is_empty() { open.app.update(); false } else { true }).expect("it shows");
        println!("{who}: the longsword is on the stage {late} frames after the body holds it");
        assert!(late <= 1 && open.drawn("iron dagger").is_empty(), "{who}: {late} frames late");
        open.dressed();

        // Off: at ease, its gestures back.
        let at = open.hold_of("iron longsword");
        open.drag(at, Vec2::new((at.x + 0.45).min(0.98), 0.1));
        assert!(!open.on("iron longsword"), "{who}: dragged off");
        open.dressed();
        (0..3).for_each(|_| open.app.update());
        assert_eq!((open.param(open.double(), params::STANCE), open.playing()), (Stance::None.value(), Some("unarmed")), "{who}");
        assert!(open.drawn("iron longsword").is_empty());
        assert_eq!((open.world_shows().1, open.world_shows().2), (before.1, before.2), "{who}: the world's stance");
    }
}

/// A light held beside a two-handed weapon steps back on the stage, by its own record, and its arm comes down; in the world,
/// where that weapon is put away, it stays up.
#[test]
fn real_install_the_off_hand_steps_back_on_the_stage_for_a_two_hander() {
    let light = "light_com_torch_01";
    let Some(mut open) = open_as(&["iron claymore", light], Readiness::Sheathed, RoleLayers::world()) else { return };
    open.wear(light);
    (0..3).for_each(|_| open.app.update());
    assert!(!open.drawn(light).is_empty() && !open.drawn("iron dagger").is_empty(), "beside a dagger both show");
    assert_eq!(open.param(open.double(), params::TORCH), 1.0);
    open.wear("iron claymore");
    (0..3).for_each(|_| open.app.update());
    if !open.on(light) {
        // The rules of the bag took it out of the hand already.
        println!("the claymore takes the light off");
        assert!(open.prop(light).is_none());
        return;
    }
    assert!(open.drawn(light).is_empty() && !open.drawn("iron claymore").is_empty(), "the light steps back");
    let (double, world) = (open.double(), open.world_body());
    assert_eq!((open.param(double, params::TORCH), open.param(double, params::STANCE)), (0.0, Stance::TwoClose.value()));
    assert_eq!((open.param(world, params::TORCH), open.param(world, params::STANCE)), (1.0, Stance::None.value()));
    let there = open.prop(light).unwrap().entity;
    assert_eq!(open.app.world().get::<Visibility>(there), Some(&Visibility::Inherited), "up in the world");
}

/// The close-up of the weapon's slot holds the weapon: the middle of a short, a long and a two-handed one is in the picture,
/// and the hand with it.
#[test]
fn real_install_the_weapon_slots_close_up_holds_the_weapon() {
    let blades = ["iron dagger", "iron longsword", "iron claymore"];
    let Some(mut open) = open_as(&blades[1..], Readiness::Sheathed, RoleLayers::first_person(true)) else { return };
    let slot = RecordId::new("carried_right");
    for item in blades {
        if !open.on(item) {
            open.wear(item);
        }
        open.app.world_mut().get_mut::<InventoryScreen>(open.screen).unwrap().choose_wear_slot(&slot);
        open.settled();
        let aimed = open.app.world().get::<InventoryScreen>(open.screen).unwrap();
        assert!(aimed.wear_aimed() && aimed.wear_slot() == Some(&slot), "the camera is on the slot");
        let (hand, middle) = (open.bone("Bip01 R Hand"), open.middle_of(item));
        println!("{item}: the hand at {hand}, the weapon's middle at {middle}");
        let inside = Rect::new(0.05, 0.05, 0.95, 0.95);
        assert!(inside.contains(hand) && inside.contains(middle), "{item}: hand {hand}, middle {middle}");
        assert_eq!(open.seen(Vec2::ZERO).0, None);
        open.hold_of(item);
    }
}

/// What is shot or thrown: a bow, a crossbow and a thrown weapon are in the hand in the stance our graph has for them;
/// ammunition is nowhere on the body, as in the world.
#[test]
fn real_install_ranged_weapons_are_in_the_hand_and_ammunition_is_not() {
    use tes3::esp::WeaponType as W;
    let Some(game) = mw_testkit::game() else { return };
    let mut all: Vec<(&RecordId, W)> = game.db.iter::<tes3::esp::Weapon>().map(|(id, w)| (id, w.data.weapon_type)).collect();
    all.sort_by(|a, b| a.0.as_str().cmp(b.0.as_str()));
    let of = |kind: W| all.iter().find(|(id, t)| *t == kind && ["chitin", "iron", "steel"].iter().any(|m| id.as_str().starts_with(m))).expect("one of each").0.as_str().to_owned();
    let shot = [(of(W::MarksmanBow), Stance::OneHand), (of(W::MarksmanCrossbow), Stance::Crossbow), (of(W::MarksmanThrown), Stance::OneHand)];
    let ammunition = [of(W::Arrow), of(W::Bolt)];
    let more: Vec<&str> = shot.iter().map(|s| s.0.as_str()).chain(ammunition.iter().map(String::as_str)).collect();
    let Some(mut open) = open_as(&more, Readiness::Sheathed, RoleLayers::world()) else { return };
    for item in &ammunition {
        open.wear(item);
        assert!(open.on(item) && open.prop(item).is_none(), "{item} is equipped and not shown");
    }
    for (item, stance) in shot {
        open.wear(&item);
        (0..3).for_each(|_| open.app.update());
        let held: Vec<&str> = open.app.world().get::<HeldProps>(open.body).unwrap().props.iter().filter(|p| p.item.hand == Hand::Main).map(|p| p.item.item.as_str()).collect();
        assert_eq!(held, [item.as_str()]);
        let off = open.hand_gap(&item);
        println!("{item}: {} meshes, {off:.2} m from the weapon bone, stance {stance:?}, row {:?}", open.drawn(&item).len(), open.playing());
        assert!(!open.drawn(&item).is_empty() && off < 0.5, "{item}: {off}");
        assert_eq!(open.param(open.double(), params::STANCE), stance.value(), "{item}");
        open.hold_of(&item);
    }
}
