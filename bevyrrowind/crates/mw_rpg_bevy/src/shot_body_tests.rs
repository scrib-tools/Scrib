//! What stays in a body, from the drawn bow to the search of the dead, on made-up records and a synthetic biped. No picture: how it
//! looks nobody has judged here.

use bevy_camera::visibility::RenderLayers;
use bevy_ecs::system::RunSystemOnce;
use bevy_transform::TransformPlugin;
use mw_walkers_bevy::physics::Dead;
use sf_anim::fixtures::{biped, gait};
use sf_anim::{ClipRules, CookSettings, cook_clip};
use sf_anim_bevy::{AnimAsset, Animator, SkeletonBinding, spawn_rig};
use sf_anim_graph::{CompileSource, compile_str};
use sf_bake::ProductKey;
use sf_character_bevy::{CharacterPlacement, OutfitAssets};
use sf_combat::GuardResult;
use sf_combat_bevy::lodge::Lodged;
use sf_rpg::{ActorKey, AttrValue};
use sf_shots_bevy::body::{BodyShots, KeptPiece};
use sf_shots_bevy::look::{FlightBody, FlightLook, HeldLooks};
use sf_world::{PlacementId, WorldspaceId};
use sf_world_bevy::{ActiveWorldspace, SubtreeLayers, WorldOverlay};
use tes3::esp::Weapon;

use super::*;
use crate::body_loot::body_store;
use crate::cast::bolt_look_tests::drawable;
use crate::inventory::{ItemsTaken, TakenSource};
use crate::shot_body::LODGED_BLOB;

const WHO: &str = "stick_bender";
const PLACE: PlacementId = PlacementId((0xB2 << 64) | 3);
const BODIES: &str = "combat.ranged.stick.bodies.enabled";
const MULT: &str = "mw.combat.ranged.recover.body_mult";
/// Of the body, not of the flight.
const LAYER: usize = 9;

struct Walk(sf_anim::Clip);

impl CompileSource for Walk {
    fn clip(&mut self, reference: &str) -> Result<(ProductKey, sf_anim::Clip), String> {
        Ok((ProductKey::new("anim.cook", reference), self.0.clone()))
    }
    fn subgraph(&mut self, _: &str) -> Result<sf_anim_graph::asset::GraphAsset, String> {
        Err("none".into())
    }
}

fn biped_asset() -> Arc<AnimAsset> {
    let skeleton = biped();
    let walk = gait(&skeleton, "walk", 1.0, 1.4, 0.5, 0.6, &[("thigh_l", "foot_l", 0.0), ("thigh_r", "foot_r", 0.5)]);
    let clip = cook_clip(&skeleton, &walk, &ClipRules::default(), &CookSettings::default()).unwrap();
    let ron = r#"(nodes: {"walk": Clip(clip: "walk")}, layers: [(node: "walk")])"#;
    let graph = compile_str("walk", ron, &skeleton, &mut Walk(clip.clone())).unwrap();
    let clips = graph.clips.iter().map(|_| Arc::new(clip.clone())).collect();
    Arc::new(AnimAsset::new(Arc::new(skeleton), Arc::new(graph), clips).unwrap())
}

/// `dressed` is drawn as a biped with skin on every joint.
fn dress(app: &mut App, dressed: Entity) -> Entity {
    let asset = biped_asset();
    let world = app.world_mut();
    let body = world.spawn((Transform::IDENTITY, ChildOf(dressed))).id();
    let skeleton = Arc::clone(&asset.skeleton);
    world.run_system_once(move |mut commands: Commands| _ = spawn_rig(&mut commands, body, &skeleton)).unwrap();
    let mut outfit = OutfitAssets::default();
    outfit.joints = asset.skeleton.names().to_vec();
    let outfit = Arc::new(outfit);
    world.entity_mut(body).insert(Animator::new(asset));
    let key = OutfitCacheKey { skeleton: "made_up".into(), outfit: OutfitKey(0), lod: 0, shape: 0, bodies: SmoothBodies::default(), roles: false };
    let parts = CharacterBody { body, skeleton: "made_up".into(), key, outfit, meshes: Vec::new(), cloth_joints: Vec::new() };
    world.entity_mut(dressed).insert((parts, RenderLayers::layer(LAYER)));
    body
}

/// The bow, and nobody but a peaceful placed [`WHO`] who carries 3 `blunt_twig`; everything on.
fn range() -> (Rig, Entity) {
    let here = WorldspaceId::new("here");
    let mut rig = Rig::with(true, "blunt_twig", |app, db| {
        drawable(app, &[people::melee::MODEL], &here);
        app.add_plugins(TransformPlugin).insert_resource(ActiveWorldspace(Some(here.clone()))).init_resource::<WorldOverlay>();
        crate::stats::add(app, Some(db.clone()));
        app.init_resource::<Heard>().add_message::<AiDamaged>();
        sf_ai_bevy::damage::add_hits(app);
        app.add_systems(FixedUpdate, hear.after(AiPerceptionSystems::Damage));
    });
    rig.app.world_mut().despawn(rig.target);
    let who = rig.walker(mw_actors::NPC_KIND, WHO, FAR_M);
    rig.app.world_mut().entity_mut(who).insert(CharacterPlacement(PLACE));
    dress(&mut rig.app, who);
    rig.set(BODIES, true);
    rig.set(MULT, 4.0);
    (rig, who)
}

impl Rig {
    fn shoot_it(&mut self) {
        self.draw(90);
        self.ticks(130);
        assert_eq!((self.flying(), self.app.world().resource::<BodyShots>().len(), self.app.world().resource::<HeldLooks>().len()), (0, 0, 0));
        assert_eq!(self.count::<FlightLook>(), 0, "no look is left behind");
    }

    fn count<C: Component>(&mut self) -> usize {
        let world = self.app.world_mut();
        world.query::<&C>().iter(world).count()
    }

    /// The condition of each `blunt_twig` in the store of [`WHO`].
    fn twigs(&mut self) -> Vec<Option<AttrValue>> {
        let records = self.app.world().resource::<ItemRecords>().0.clone();
        let mut rpg = self.app.world_mut().resource_mut::<Rpg>();
        let store = body_store(&mut rpg.state, &records, ActorKey(PLACE.0), mw_actors::NPC_KIND, &RecordId::new(WHO));
        let stacks = store.loadout.inventory().stacks().iter().filter(|s| s.item == RecordId::new("blunt_twig"));
        stacks.flat_map(|s| vec![s.attrs.get(&RecordId::new(mw_rpg::ATTR_HEALTH)).cloned(); s.count as usize]).collect()
    }

    fn aside(&self) -> bool {
        self.app.world().resource::<WorldOverlay>().0.read().unwrap().state(PLACE, LODGED_BLOB).is_some()
    }

    fn dies(&mut self, who: Entity) {
        self.app.world_mut().entity_mut(who).insert(Dead);
        self.ticks(1);
    }
}

/// The model that flew hangs on a joint, in the body's layers. Alive, its store and so its quiver are what they were; dead, there is one
/// piece more, as worn as it was shot, once, also after the body came back; taking it takes the look along.
#[test]
fn a_shot_stays_in_the_body_and_is_found_on_the_dead() {
    let (mut rig, who) = range();
    let worn = Attrs::new().with(mw_rpg::ATTR_HEALTH, AttrValue::Int(7));
    let stack = {
        let loadout = &mut rig.app.world_mut().resource_mut::<Rpg>().state.pc.loadout;
        let all = loadout.inventory().stacks()[0].id;
        loadout.take(all, 3).unwrap();
        loadout.add(RecordId::new("blunt_twig"), 3, worn).unwrap();
        loadout.inventory().stacks()[0].id
    };
    rig.app.world_mut().write_message(UseItemRequest { player: PlayerId::HOST, stack, slot: None });
    rig.ticks(3);
    rig.draw(90);
    let world = rig.app.world_mut();
    let flew = world.query_filtered::<Entity, With<FlightBody>>().single(world).unwrap();
    rig.ticks(130);
    let world = rig.app.world();
    let lodged = world.get::<Lodged>(flew).expect("the model that flew");
    assert_eq!((lodged.who, world.get::<ChildOf>(flew).unwrap().parent()), (who, lodged.joint));
    let body = world.get::<CharacterBody>(who).unwrap().body;
    assert!(world.get::<SkeletonBinding>(body).unwrap().joints.contains(&lodged.joint));
    assert_eq!(world.get::<SubtreeLayers>(flew).unwrap().0, RenderLayers::layer(LAYER));
    assert_eq!((rig.count::<Lodged>(), rig.count::<FlightBody>(), rig.count::<FlightLook>()), (1, 1, 0));

    assert!(rig.aside() && rig.twigs() == vec![None; 3], "alive it has what it had");
    rig.dies(who);
    let found = |rig: &mut Rig| rig.twigs().iter().filter(|h| **h == Some(AttrValue::Int(7))).count();
    assert_eq!((rig.twigs().len(), found(&mut rig), rig.aside(), rig.count::<Lodged>()), (4, 1, false, 1));
    rig.app.world_mut().entity_mut(who).remove::<Dead>();
    rig.dies(who);
    assert_eq!((rig.twigs().len(), found(&mut rig)), (4, 1), "once");

    let from = TakenSource::Holder(Holder::Actor(ActorKey(PLACE.0)));
    rig.app.world_mut().write_message(ItemsTaken { player: PlayerId::HOST, from, item: RecordId::new("blunt_twig"), count: 1 });
    rig.ticks(2);
    assert_eq!((rig.count::<Lodged>(), rig.count::<KeptPiece>()), (0, 0));
}

/// None at a share of 0 and none without a place, but the look; with the switch off nothing at all; a clear takes the looks.
#[test]
fn the_share_the_place_the_switch_and_a_clear() {
    for (bodies, mult, placed, want) in [(true, 0.0, true, 1), (true, 4.0, false, 1), (false, 4.0, true, 0)] {
        let (mut rig, who) = range();
        rig.set(BODIES, bodies);
        rig.set(MULT, mult);
        if !placed {
            rig.app.world_mut().entity_mut(who).remove::<CharacterPlacement>();
        }
        rig.shoot_it();
        assert_eq!(rig.heard().hits.len(), 1);
        assert_eq!((rig.count::<Lodged>(), rig.count::<KeptPiece>(), rig.aside()), (want, 0, false), "{bodies} {mult} {placed}");
        rig.app.world_mut().write_message(ClearProjectiles);
        rig.ticks(2);
        assert_eq!((rig.count::<Lodged>(), rig.count::<FlightBody>()), (0, 0));
    }
}

/// An enchanted one stays to be seen and is never got back.
#[test]
fn an_enchanted_one_is_not_got_back() {
    let (mut rig, _) = range();
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    let src = db.add_source("test", &[]);
    let old = rig.app.world().resource::<ItemRecords>().0.clone();
    for id in ["blunt_twig", "bent_stick"] {
        let id = RecordId::new(id);
        db.define(src, id.clone(), Weapon { enchanting: "zing_e".into(), ..old.get::<Weapon>(&id).unwrap().clone() }).unwrap();
    }
    db.register_serde::<ProjectileSpec>(PROJECTILE_KIND).unwrap();
    db.define(src, RecordId::new("arrow"), old.get::<ProjectileSpec>(&RecordId::new("arrow")).unwrap().clone()).unwrap();
    rig.app.insert_resource(ItemRecords(Arc::new(db)));
    rig.shoot_it();
    assert_eq!((rig.count::<Lodged>(), rig.count::<KeptPiece>(), rig.aside()), (1, 0, false));
}

/// A raised guard of the shipped sword sheet, facing the archer: the hit lands guarded and nothing stays. Unguarded, it does.
#[test]
fn a_real_guard_keeps_it_out() {
    for guards in [true, false] {
        let (mut rig, who) = range();
        rig.app.world_mut().despawn(who);
        let sheet = rig.app.world().resource::<PlayerCombat>().sheet.clone().unwrap();
        let p = MoverParams::default();
        let fighter = mw_combat::fighter(CharacterId(7), &sheet, 100.0, 100.0, (p.radius, p.height), true);
        let stand = ActionBody::new(Locomotion::new(WorldPos::ORIGIN.offset(Vec3::Z * 8.0), std::f32::consts::PI), p, WorldPos::ORIGIN);
        let mut stance = ActionCharacter::new(CharacterId(7), ActionState::new(RuleKey::of("loco")), CharacterParams::default());
        if guards {
            stance.command.buttons.held.insert(ActionClass::Guard);
            stance.state.mov = sheet.rule_key("guard");
        }
        let dummy = rig.app.world_mut().spawn((stance, stand, Combatant::new(fighter), Transform::IDENTITY)).id();
        let dressed = rig.app.world_mut().spawn((Character::record("NPC_", RecordId::new("zorp")), Transform::IDENTITY, ChildOf(dummy))).id();
        dress(&mut rig.app, dressed);
        rig.shoot_it();
        let hit = &rig.heard().hits[0];
        assert_eq!((hit.defender, hit.guard == GuardResult::Unguarded, rig.count::<Lodged>()), (dummy, !guards, usize::from(!guards)));
    }
}

/// Nothing of this runs on a tick in which no shot lands in a body.
#[test]
fn a_tick_without_a_shot_in_a_body_runs_nothing() {
    let (mut rig, _) = range();
    rig.app.world_mut().clear_trackers();
    let ran = |rig: &Rig| rig.app.world().resource_ref::<BodyShots>().last_changed();
    let before = ran(&rig);
    rig.ticks(30);
    assert_eq!(ran(&rig), before);
    rig.shoot_it();
    let last = ran(&rig);
    assert_ne!(last, before);
    rig.ticks(30);
    assert_eq!(ran(&rig), last);
}
