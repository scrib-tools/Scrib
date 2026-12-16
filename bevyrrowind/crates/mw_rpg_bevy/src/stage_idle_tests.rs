//! The stage's double over the real install, the game paused, without a GPU (the rig of `wear_camera::headless_tests`). How
//! the idle looks is the owner's to judge. Run: `cargo test -p mw_rpg_bevy stage_idle::`.

#![allow(clippy::float_cmp)] // parameters are copied, not computed

use std::sync::Arc;
use std::time::Duration;

use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use mw_graphs::names::{params, slots};
use sf_anim_bevy::{AnimEvent, AnimPreview, AnimStats, SkeletonBinding};
use sf_anim_graph::{MontageClip, SlotRequest};
use sf_character::{CharacterState, Readiness};
use sf_character_bevy::{Character, CharacterReadiness, StageCopy};
use sf_ui_screens::InventoryLayout;

use super::*;
use crate::wear_camera::headless_tests::{Rig, open, open_as, open_with};

/// Real seconds of a frame.
const FRAME: f32 = 1.0 / 30.0;

impl Rig {
    fn pause(&mut self) {
        self.app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(FRAME)));
        self.frames(30);
        self.app.world_mut().resource_mut::<Time<Virtual>>().pause();
        self.frames(2);
    }

    fn world_body(&self) -> Entity {
        self.app.world().get::<CharacterBody>(self.body).unwrap().body
    }

    fn double(&self) -> Option<Entity> {
        self.app.world().get::<StageDouble>(self.body)?.body()
    }

    /// The local transforms of a rig's bones.
    fn pose(&self, body: Entity) -> Vec<Transform> {
        let binding = self.app.world().get::<SkeletonBinding>(body).unwrap();
        binding.joints.iter().map(|&j| *self.app.world().get::<Transform>(j).unwrap()).collect()
    }

    fn animator(&self, body: Entity) -> &Animator {
        self.app.world().get::<Animator>(body).unwrap()
    }

    fn param(&self, body: Entity, name: &str) -> f32 {
        let a = self.animator(body);
        a.instance.params.get(a.param(name).unwrap())[0]
    }

    fn events(&mut self) -> usize {
        self.app.world_mut().resource_mut::<Messages<AnimEvent>>().drain().count()
    }

    fn previews(&mut self) -> usize {
        self.app.world_mut().query_filtered::<Entity, With<AnimPreview>>().iter(self.app.world()).count()
    }

    /// The player's hands are emptied.
    fn empty_hands(&mut self) {
        self.app.world_mut().entity_mut(self.body).insert(mw_actors_bevy::held::EquippedHeld(Vec::new()));
        for _ in 0..600 {
            self.frames(1);
            if self.app.world().get::<HeldProps>(self.body).is_none_or(|h| h.props.is_empty()) {
                return;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        panic!("the hands are empty");
    }

    fn rows(&mut self, rows: &str) {
        let mut db = RecordDb::new();
        sf_ui_inventory::register_kinds(&mut db).unwrap();
        let framework = include_str!("../../../../superfargoth/base/framework/records/inventory.ron");
        let mut read = |name: &str, text: &str| {
            let source = db.add_source(name, &[]);
            sf_records::apply_record_file(&mut db, source, text, sf_records::RecordFormat::Ron).unwrap().errors
        };
        read("framework", framework);
        read("base", include_str!("../../../base/records/inventory.ron"));
        let errors = read("mod", rows);
        assert!(errors.is_empty(), "{errors:?}");
        self.app.insert_resource(ItemRecords(Arc::new(db)));
    }
}

/// The largest turn of a bone between two poses, degrees.
fn turn(a: &[Transform], b: &[Transform]) -> f32 {
    a.iter().zip(b).map(|(a, b)| a.rotation.angle_between(b.rotation).to_degrees()).fold(0.0, f32::max)
}

/// Paused, the double moves and the body in the world does not, not for one frame; every drawn copy hangs on the double;
/// nothing is sent; the bag and back, and closing, leave the world's body as it was.
#[test]
fn the_double_moves_and_the_world_body_never_does() {
    let Some(mut rig) = open() else { return };
    rig.pause();
    let world = rig.world_body();
    let before = rig.pose(world);
    rig.events();
    for round in 0..2 {
        rig.layout(InventoryLayout::Wear);
        let double = rig.double().expect("a double on the stage");
        let first = rig.pose(double);
        let mut moved = 0.0_f32;
        for _ in 0..90 {
            rig.frames(1);
            assert_eq!(rig.pose(world), before, "the body in the world stays");
            assert!(!rig.animator(world).posed());
            moved = moved.max(turn(&first, &rig.pose(double)));
        }
        println!("round {round}: the idle turns a bone by up to {moved:.1} deg in 3 s");
        assert!(moved > 0.2, "it stands alive: {moved} deg");
        let (parts, copies) = rig.counts();
        assert!(parts > 3 && parts == copies, "{parts} parts, {copies} copies");
        let world_joints = rig.app.world().get::<SkeletonBinding>(world).unwrap().joints.clone();
        let mut skins = rig.app.world_mut().query_filtered::<&bevy::mesh::skinning::SkinnedMesh, With<StageCopy>>();
        assert!(skins.iter(rig.app.world()).all(|s| s.joints.iter().all(|j| !world_joints.contains(j))), "no copy is on the world's bones");
        rig.layout(InventoryLayout::Carry);
        assert_eq!((rig.double(), rig.previews(), rig.counts().1), (None, 0, 0), "nothing is left of it");
        assert_eq!(rig.pose(world), before, "the same pose after it");
    }
    assert_eq!(rig.events(), 0, "no event");
}

/// Opened with the weapon put away: the double has it out and takes its stance, the world's body does not. A robe and a weapon
/// drawn in the world come while it plays: the double has them, and the world's body keeps the new stance after closing. Prints what the double costs.
#[test]
fn what_is_put_on_and_drawn_while_it_plays_is_on_the_double() {
    let Some(mut rig) = open_with("player", mw_physics::ClothMode::Robes) else { return };
    rig.app.world_mut().entity_mut(rig.body).insert(CharacterReadiness(Readiness::Sheathed));
    rig.pause();
    let world = rig.world_body();
    let cpu = |rig: &mut Rig| {
        let mut us = [0.0_f32; 2];
        for _ in 0..60 {
            rig.frames(1);
            let s = rig.app.world().resource::<AnimStats>();
            us[0] += s.cpu_us / 60.0;
            us[1] += s.apply_us / 60.0;
        }
        us
    };
    let idle = cpu(&mut rig);
    rig.layout(InventoryLayout::Wear);
    let open = cpu(&mut rig);
    println!("anim evaluate / apply us a frame (this build): paused {idle:.1?}, with the double {open:.1?}");
    let double = rig.double().unwrap();
    assert_eq!(rig.param(world, params::STANCE), 0.0, "put away in the world");
    let out = rig.param(double, params::STANCE);
    assert!(out > 0.0, "out on the stage");

    let (parts, _) = rig.counts();
    if let Character::Record { state: CharacterState { worn, .. }, .. } = &mut *rig.app.world_mut().get_mut::<Character>(rig.body).unwrap() {
        worn.get_or_insert_with(Vec::new).push(RecordId::new("common_robe_01"));
    }
    rig.app.world_mut().entity_mut(rig.body).insert(CharacterReadiness(Readiness::Drawn));
    let cloth = |rig: &Rig| rig.animator(double).instance.cloth().len();
    for _ in 0..600 {
        rig.frames(1);
        std::thread::sleep(Duration::from_millis(2));
        if cloth(&rig) > 0 {
            break;
        }
    }
    assert!(cloth(&rig) > 0, "the robe's cloth runs on the double");
    rig.frames(20);
    let (now, copies) = rig.counts();
    println!("{parts} parts before the robe, {now} with it, cloth parts {}", cloth(&rig));
    assert_eq!(now, copies);
    assert_eq!(rig.double(), Some(double), "the same double");
    let stance = rig.param(world, params::STANCE);
    assert!(stance > 0.0 && rig.param(double, params::STANCE) == stance && stance == out, "the weapon's stance: {stance}");
    assert_eq!(rig.app.world().resource::<StageIdles>().playing().map(RecordId::as_str), Some("armed"));

    // The weapon's copy is in the double's hand, not in the world's.
    let hand = |rig: &Rig, body: Entity| {
        let bone = rig.app.world().get::<SkeletonBinding>(body).unwrap().find(&rig.animator(body).asset.skeleton, "Weapon Bone").unwrap();
        rig.app.world().get::<GlobalTransform>(bone).unwrap().translation()
    };
    let rigid: Vec<Entity> = rig.app.world_mut().query_filtered::<Entity, (With<StageCopy>, Without<bevy::mesh::skinning::SkinnedMesh>)>().iter(rig.app.world()).collect();
    assert!(!rigid.is_empty(), "the dagger is drawn");
    for e in rigid {
        let at = rig.app.world().get::<GlobalTransform>(e).unwrap().translation();
        let (ours, theirs) = (at.distance(hand(&rig, double)), at.distance(hand(&rig, world)));
        println!("the dagger is {ours:.2} m from the double's hand, {theirs:.2} m from the world's");
        assert!(ours < 0.2, "it is held: {ours} m");
    }
    rig.layout(InventoryLayout::Carry);
    assert_eq!(rig.param(world, params::STANCE), stance, "closing does not bring the old stance back");
}

/// Opened in mid-swing: the double stands, the world's body stays in its clip and goes on from there.
#[test]
fn opening_in_mid_swing_leaves_the_swing_where_it_was() {
    let Some(mut rig) = open() else { return };
    rig.app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(FRAME)));
    rig.frames(10);
    let world = rig.world_body();
    let slot = {
        let mut a = rig.app.world_mut().get_mut::<Animator>(world).unwrap();
        let asset = a.asset.clone();
        let slot = asset.graph.slot(slots::UPPER).unwrap();
        let clip = asset.graph.slot_clip("WeaponOneHand@chop").unwrap();
        a.instance.play_slot(&asset.binding(), slot, SlotRequest::new(MontageClip::Bound(clip))).unwrap();
        slot
    };
    rig.frames(4);
    rig.app.world_mut().resource_mut::<Time<Virtual>>().pause();
    rig.frames(2);
    let swing = |rig: &Rig| format!("{:?}", rig.animator(world).instance.montage(slot).expect("the swing is on"));
    let (was, pose) = (swing(&rig), rig.pose(world));
    rig.layout(InventoryLayout::Wear);
    rig.frames(60);
    assert!(rig.animator(rig.double().unwrap()).instance.montage(slot).is_none(), "the double does not swing");
    assert!(turn(&pose, &rig.pose(rig.double().unwrap())) > 5.0, "it stands otherwise");
    rig.layout(InventoryLayout::Carry);
    assert_eq!((swing(&rig), rig.pose(world)), (was.clone(), pose));
    rig.app.world_mut().resource_mut::<Time<Virtual>>().unpause();
    rig.frames(2);
    assert_ne!(swing(&rig), was, "and goes on");
}

/// A row of a mod plays, its gestures come in real time and not while a slot is aimed; a shot on a bone holds still until the
/// bone strays; a row with an unknown word is named and left out; off is the body in the world.
#[test]
fn a_made_up_row_plays_and_a_wrong_word_is_named() {
    let Some(mut rig) = open() else { return };
    rig.empty_hands();
    rig.rows(r#"[
        define(kind: "inv.stage_idle", id: "made_up", value: (when: {"stance": 0.0}, follow: ["stance"], every_s: (0.4, 0.5), gestures: [(set: {"idle_variant": 5.0}, fire: "fidget")], order: -5)),
        define(kind: "inv.stage_idle", id: "typo", value: (when: {"stance": "onehand"}, order: -9)),
    ]"#);
    let (_, bad) = rows(&rig.app.world().resource::<ItemRecords>().0);
    assert!(bad.len() == 1 && bad[0].contains("typo") && bad[0].contains("onehand") && bad[0].contains("1h"), "{bad:?}");
    rig.pause();
    rig.layout(InventoryLayout::Wear);
    assert_eq!(rig.app.world().resource::<StageIdles>().playing().map(RecordId::as_str), Some("made_up"));
    let double = rig.double().unwrap();
    assert_eq!(rig.param(double, params::IDLE_VARIANT), 0.0, "not yet");

    let rest = rig.pose(double);
    rig.frames(45);
    assert_eq!(rig.param(double, params::IDLE_VARIANT), 5.0, "the gesture came");
    println!("a gesture turns a bone by {:.0} deg", turn(&rest, &rig.pose(double)));

    // Close on a slot: the gesture under way ends, no other starts, and breathing does not move the camera.
    rig.app.world_mut().get_mut::<InventoryScreen>(rig.screen).unwrap().choose_wear_slot(&RecordId::new("helmet"));
    rig.frames(2);
    rig.app.world_mut().get_mut::<Animator>(double).unwrap().set_float(params::IDLE_VARIANT, 0.0);
    rig.frames(400);
    let shot = rig.shot();
    rig.frames(90);
    assert_eq!(rig.param(double, params::IDLE_VARIANT), 0.0, "no gesture while the camera is close");
    assert_eq!(rig.shot(), shot, "breathing does not move the camera");
    rig.app.world_mut().resource_mut::<crate::inventory_ui::InventoryCameraSettings>().shot_slack_m = 0.0;
    rig.frames(10);
    assert_ne!(rig.shot(), shot, "without slack it would");

    rig.app.world_mut().resource_mut::<StageIdleSettings>().on = false;
    rig.frames(4);
    let (parts, copies) = rig.counts();
    assert!(rig.double().is_none() && parts == copies, "off: the copies are on the world's body: {parts}, {copies}");
    rig.app.world_mut().resource_mut::<StageIdleSettings>().on = true;
    rig.frames(4);
    assert!(rig.double().is_some() && rig.counts().1 == parts, "and on again");
}

/// A player of a beast race stands in an idle or still, never in a broken pose.
#[test]
fn a_beast_stands_whole() {
    let Some(game) = mw_testkit::game() else { return };
    let beasts = ["Argonian", "Khajiit"].map(|race| {
        game.db.iter::<tes3::esp::Npc>().find(|(_, n)| n.race.eq_ignore_ascii_case(race)).map(|(id, _)| id.as_str().to_owned()).expect("one of each")
    });
    for id in beasts {
        let Some(mut rig) = open_as(&id) else { return };
        rig.pause();
        rig.layout(InventoryLayout::Wear);
        rig.frames(60);
        let shown = rig.double().unwrap_or_else(|| rig.world_body());
        println!("{id}: {}", if rig.double().is_some() { "idle" } else { "still" });
        let root = rig.app.world().get::<GlobalTransform>(rig.body).unwrap().translation();
        let head = rig.app.world().get::<SkeletonBinding>(shown).unwrap().find(&rig.animator(shown).asset.skeleton, "Bip01 Head").unwrap();
        let up = rig.app.world().get::<GlobalTransform>(head).unwrap().translation().y - root.y;
        assert!((1.2..2.2).contains(&up), "{id}: its head is {up} m up");
        assert!(rig.pose(shown).iter().all(Transform::is_finite));
        let (parts, copies) = rig.counts();
        assert_eq!(parts, copies);
    }
}
