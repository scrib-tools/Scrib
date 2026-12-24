//! A game with no wander and no activities: a made-up [`Person`] sits down on a made-up chair under its directive and gets
//! up at its end, with the engine's host alone ([`add`] over [`Person`] and [`NoOrder`]). No navmesh: it stands at the entrance.
#![allow(clippy::default_trait_access, reason = "empty verb and disabled lists: this crate has no smallvec dependency")]

use std::sync::Arc;
use std::time::Duration;

use bevy_time::TimeUpdateStrategy;
use sf_ai::{DirectiveSpec, DirectiveStack, GameTime, ModernPolicy};
use sf_anim::fixtures::{biped, gait};
use sf_anim::{ClipRules, CookSettings, cook_clip};
use sf_anim_bevy::AnimAsset;
use sf_anim_graph::{CompileSource, compile_str};
use sf_bake::ProductKey;
use sf_ids::ActorKey;
use sf_interaction_bevy::sf_interaction::{ClipFamily, IkTargets, InteractableDef, Occupancy, SlotKind, VerbDef};
use sf_interaction_bevy::{IndexChange, InteractionPlugin};
use sf_world::WorldspaceId;

use super::*;
use crate::Person;

const CHAIR: PlacementId = PlacementId(1);
const FRONT: Vec3 = Vec3::new(0.0, 0.0, 0.6);

struct OneClip(sf_anim::Clip);

impl CompileSource for OneClip {
    fn clip(&mut self, reference: &str) -> Result<(ProductKey, sf_anim::Clip), String> {
        Ok((ProductKey::new("anim.cook", reference), self.0.clone()))
    }
    fn subgraph(&mut self, _: &str) -> Result<sf_anim_graph::asset::GraphAsset, String> {
        Err("none".into())
    }
}

/// A body whose one full-body clip is the sitting loop of the chair below; its arms reach.
pub(crate) fn animator() -> Animator {
    let skeleton = biped();
    let src = gait(&skeleton, "walk", 1.0, 1.4, 0.5, 0.6, &[("thigh_l", "foot_l", 0.0), ("thigh_r", "foot_r", 0.5)]);
    let clip = cook_clip(&skeleton, &src, &ClipRules::default(), &CookSettings::default()).unwrap();
    let ron = format!(
        r#"(nodes: {{"walk": Clip(clip: "walk"), "full_slot": Slot(slot: "{POSE_SLOT}", input: "walk")}}, layers: [(node: "full_slot")], slot_clips: ["seat.stool.b48.loop"],
            limbs: [(name: "arm_l", joints: [Joint("upperarm_l"), Joint("forearm_l"), Joint("hand_l")]),
                (name: "arm_r", joints: [Joint("upperarm_r"), Joint("forearm_r"), Joint("hand_r")]),
            ], procedural: [LimbIk(limb: "arm_l", target: "hand_l"), LimbIk(limb: "arm_r", target: "hand_r")])"#
    );
    let graph = compile_str("person", &ron, &skeleton, &mut OneClip(clip.clone())).unwrap();
    let clips = graph.clips.iter().map(|_| Arc::new(clip.clone())).collect();
    Animator::new(Arc::new(AnimAsset::new(Arc::new(skeleton), Arc::new(graph), clips).unwrap()))
}

fn stool() -> Arc<InteractableDef> {
    let slot = SlotDef {
        kind: SlotKind::Pose { family: TagId::of("seat") },
        local: Frame { translation: Vec3::ZERO, rotation: Quat::IDENTITY },
        band: 0.48,
        verb: VerbDef { verb: TagId::of("sit"), priority: 10, requires: TagFilter::default() },
        entrances: std::iter::once(Entrance { side: Side::Front, approach: FRONT }).collect(),
        clips: ClipFamily("seat.stool".to_owned()),
        ik: IkTargets::default(),
        reach: 0.0,
        occupancy: Occupancy::Pose,
        control: None,
        users: TagFilter::default(),
        group: None,
        queue: None,
    };
    Arc::new(InteractableDef {
        id: RecordId::new("stool"),
        slots: vec![slot],
        verbs: Default::default(),
        material: None,
        destructible: None,
        carry: None,
        adverts: Vec::new(),
    })
}

fn feet(app: &App, e: Entity) -> Vec3 {
    app.world().get::<Mover>(e).unwrap().loco.position.to_f64().as_vec3()
}

#[test]
fn a_person_of_a_game_without_a_wander_sits_down_and_gets_up() {
    let mut app = App::new();
    app.add_plugins((bevy_time::TimePlugin, InteractionPlugin))
        .insert_resource(Time::<Fixed>::from_hz(60.0))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .init_resource::<AiDirectives>();
    add::<Person, NoOrder>(&mut app);

    let owner = app.world_mut().spawn_empty().id();
    let object = Frame { translation: Vec3::ZERO, rotation: Quat::IDENTITY };
    app.world_mut().write_message(IndexChange::Insert { placement: CHAIR, def: stool(), object, owner, disabled: Default::default() });

    let (key, ws) = (ActorKey(7), WorldspaceId::new("made-up room"));
    let body = app.world_mut().spawn(animator()).id();
    let mut mover = Mover::new(world_pos(FRONT), 0.0, MoverParams::default(), WorldPos::ORIGIN);
    mover.animator = Some(body);
    let class = sf_nav::AgentClassId(0);
    let e = app
        .world_mut()
        .spawn((Person, AiActor(key), BodySpace(ws.clone()), mover, MoveIntent::default(), WalkerBody::default(), NavCorridor::new(key, class, ws.clone(), 1.5)))
        .id();
    let mut stack = DirectiveStack::new(key, GameTime::default());
    let place = Location::new(ws, WorldPos::ORIGIN);
    let sit = DirectiveKind::UseNear { place, radius: 3.0, want: SlotWant { all: vec!["seat".to_owned()] } };
    let id = stack.push(DirectiveSpec::new(sit, DirectiveSource::Record), GameTime::default(), &ModernPolicy, &mut Vec::new());
    app.world_mut().resource_mut::<AiDirectives>().insert(stack);

    for _ in 0..180 {
        app.update();
    }
    let used = app.world().get::<WalkerSlotUse>(e).expect("a use");
    assert!(matches!(used.phase(), SlotPhase::Using(s) if s.placement == CHAIR), "{:?}", used.phase());
    assert_eq!(used.directive(), id);
    assert!(feet(&app, e).length() < 0.05, "sits at {}", feet(&app, e));
    assert!(app.world().get::<WalkerBody>(e).unwrap().asked(BodyPart::Slot).is_some(), "the slot has its body");

    app.world_mut().resource_mut::<AiDirectives>().insert(DirectiveStack::new(key, GameTime::default()));
    for _ in 0..180 {
        app.update();
    }
    assert!(app.world().get::<WalkerSlotUse>(e).is_none(), "the use is over");
    assert!(app.world().resource::<InteractionClaims>().0.hold(UserKey::Actor(key)).is_none(), "nothing stays claimed");
    assert!((feet(&app, e) - FRONT).length() < 0.05, "stands at {}", feet(&app, e));
    assert!(app.world().get::<WalkerBody>(e).unwrap().asked(BodyPart::Slot).is_none(), "its body is its own again");
}
