//! The climb on the real player body (headless): a made-up ladder, the action layer, the game's keys, a fixture graph.

use std::sync::Arc;

use bevy_input::keyboard::KeyCode;
use bevy_math::prelude::*;
use sf_action_bevy::{ActionBody, ActionCharacter, ActionSystems};
use sf_anim::fixtures::{biped, gait};
use sf_anim::{Clip, ClipRules, CookSettings, Looping, cook_clip};
use sf_anim_bevy::{AnimAsset, AnimTier};
use sf_anim_graph::{CompileSource, compile_str};
use sf_bake::ProductKey;
use sf_console_bevy::sf_tunables_bevy::TunablesPlugin;
use sf_coords::WorldPos;
use sf_interaction_bevy::sf_interaction::data::{ObjectFacts, Vocabulary, register_kinds};
use sf_interaction_bevy::sf_interaction::{Frame, TagId, UserKey};
use sf_interaction_bevy::{ActivateCommand, IndexChange, InteractionData, InteractionPlugin, InteractionUser, Resolved, rebuild_interaction_data};
use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};
use sf_script_bevy::{PLAYER, ScriptsPlugin};
use sf_world::PlacementId;

use super::*;
use crate::combat::{PutAway, Stance};
use crate::tests::{hold_key, root};
use crate::tests_combat::armed_with;

const DT: f32 = 1.0 / 60.0;
/// What a loop of the fixture climbs.
const LOOP_M: f32 = 0.9;
const LADDER: PlacementId = PlacementId(7);
const ME: UserKey = UserKey::Player(mw_game_core::player::HOST_KEY);

struct Clips(Clip);

impl CompileSource for Clips {
    fn clip(&mut self, reference: &str) -> Result<(ProductKey, Clip), String> {
        Ok((ProductKey::new("anim.cook", reference), self.0.clone()))
    }
    fn subgraph(&mut self, _: &str) -> Result<sf_anim_graph::asset::GraphAsset, String> {
        Err("none".into())
    }
}

/// A graph whose every clip is a loop whose root rises [`LOOP_M`].
fn asset() -> Arc<AnimAsset> {
    let skeleton = biped();
    let src = gait(&skeleton, "climb", 1.0, 0.0, 0.5, 0.6, &[("thigh_l", "foot_l", 0.0), ("thigh_r", "foot_r", 0.5)]);
    let mut clip = cook_clip(&skeleton, &src, &ClipRules { looping: Looping::Whole, ..ClipRules::default() }, &CookSettings::default()).unwrap();
    let track = clip.root_motion.as_mut().expect("extracted");
    #[allow(clippy::cast_precision_loss, reason = "small")]
    let last = (track.frames.len() - 1) as f32;
    #[allow(clippy::cast_precision_loss, reason = "small")]
    track.frames.iter_mut().enumerate().for_each(|(i, f)| *f = [0.0, LOOP_M * i as f32 / last, 0.0, 0.0]);
    let ron = r#"(
        clips: {"walk": (source: "walk"), "scale.up": (source: "u"), "scale.down": (source: "d"), "scale.idle": (source: "i")},
        nodes: {"walk": Clip(clip: "walk"), "upper_slot": Slot(slot: "upper", input: "walk", group: None, mask: None),
                "full_slot": Slot(slot: "full", input: "upper_slot", group: None, mask: None)},
        layers: [(node: "full_slot")],
        slot_clips: ["scale.up", "scale.down", "scale.idle"],
    )"#;
    let graph = compile_str("climb", ron, &skeleton, &mut Clips(clip.clone())).unwrap();
    let clips = graph.clips.iter().map(|_| Arc::new(clip.clone())).collect();
    Arc::new(AnimAsset::new(Arc::new(skeleton), Arc::new(graph), clips).unwrap())
}

/// Which way the stick pushes along the view, at the ladder.
#[derive(Resource, Default)]
struct Push(f32);

/// The armed player at the foot of a ladder of 4 m, its weapon drawn.
fn at_the_foot(clips: &str) -> (App, Entity, Entity) {
    let (mut app, player) = armed_with(|app| {
        app.add_plugins((TunablesPlugin, ScriptsPlugin, InteractionPlugin)).init_resource::<Push>();
        add_parts(app);
        let play = |mut animators: Query<&mut Animator>| animators.iter_mut().for_each(|mut a| a.update(DT, AnimTier::A0));
        app.add_systems(PostUpdate, (run, play).chain());
        app.add_systems(
            FixedUpdate,
            (|push: Res<Push>, mut bodies: Query<&mut ActionCharacter>| {
                for mut c in &mut bodies {
                    c.command.stick = Vec2::new(c.command.view.yaw.sin(), c.command.view.yaw.cos()) * push.0;
                }
            })
            .after(ActionSystems::Sample)
            .before(sf_interaction_bevy::LadderSystems),
        );
    });
    let records = format!(
        r#"[define(kind: "sf.interact.verb", id: "scale", value: (label: "Scale")),
            define(kind: "sf.interact.def", id: "steps", value: (slots: {{ "way": (
                kind: Ladder((chain: [(0.0, 0.0, 0.3), (0.0, 4.0, 0.3)], rung_spacing: 0.3, clips: {clips})), verb: "scale",
                entrances: [(side: Bottom, approach: (0.0, 0.0, 0.8))],
            ) }}))]"#
    );
    let mut db = RecordDb::new();
    register_kinds(&mut db).expect("kinds");
    let source = db.add_source("mod", &[]);
    assert!(apply_record_file(&mut db, source, &records, RecordFormat::Ron).expect("parses").errors.is_empty());
    rebuild_interaction_data(app.world_mut(), &db, &Vocabulary::default());
    let facts = ObjectFacts { record: RecordId::new("steps"), model: None, class: TagId::default() };
    let Resolved::Data(def) = app.world_mut().resource_mut::<InteractionData>().resolve(&facts, None) else { panic!("a def") };
    let (def, owner) = (Arc::new(def.def.clone()), app.world_mut().spawn_empty().id());
    let object = Frame { translation: root(&app, player) - Vec3::Z * 0.8, ..Frame::default() };
    app.world_mut().write_message(IndexChange::Insert { placement: LADDER, def, object, owner, disabled: Vec::new().into() });
    let animator = app.world_mut().spawn((Animator::new(asset()), Transform::default())).id();
    let mut feed = PlayerFeed::default();
    feed.animator = Some(animator);
    let user = InteractionUser { user: ME, actor: PLAYER, priority: 200, tags: Vec::new().into() };
    app.world_mut().entity_mut(player).insert((feed, user));
    frames(&mut app, 30);
    press_f(&mut app);
    assert_eq!(stance(&app, player), Stance::Drawn);
    (app, player, animator)
}

fn frames(app: &mut App, n: usize) {
    (0..n).for_each(|_| app.update());
}

fn press_f(app: &mut App) {
    for down in [true, true, false, false] {
        hold_key(app, KeyCode::KeyF, down);
        app.update();
    }
}

fn stance(app: &App, player: Entity) -> Stance {
    *app.world().get::<Stance>(player).expect("armed")
}

fn get_on(app: &mut App, player: Entity) {
    app.world_mut().write_message(ActivateCommand { user: ME, actor: PLAYER, target: LADDER, verb: Some(TagId::of("scale")), slot: Some(0), priority: 200, tags: Vec::new().into() });
    frames(app, 40);
    assert!(app.world().get::<Carried>(player).is_some(), "on the ladder");
}

/// The clip shown and its share, the montage being in the slot.
fn shown(app: &App, player: Entity, animator: Entity) -> Option<(ClimbClip, f32)> {
    let p = app.world().get::<LadderClimb>(player).expect("on every player body").0;
    let a = app.world().get::<Animator>(animator).expect("an animator");
    let m = a.instance.montage(a.asset.graph.slot("full").expect("a slot"));
    assert_eq!(p.map(|p| p.id), m.map(|m| m.id), "only the climb plays there");
    Some((p?.clip, m?.time / a.asset.clips[0].duration))
}

fn climbed(app: &App, player: Entity) -> f32 {
    app.world().resource::<LadderUses>().of(player).expect("a climber").ride.s_m
}

#[test]
fn the_climb_follows_the_metres_with_the_weapon_away() {
    let (mut app, player, animator) = at_the_foot("Some(\"scale\")");
    get_on(&mut app, player);
    app.world_mut().write_message(PutAway);
    frames(&mut app, 60);
    assert_eq!(stance(&app, player), Stance::Sheathed);
    press_f(&mut app);
    assert_eq!(stance(&app, player), Stance::Sheathed, "no drawing up there");
    assert_eq!(shown(&app, player, animator).expect("climbs").0, ClimbClip::Idle, "at rest at the foot");
    let near = |a: f32, b: f32| (a - b).abs().min(1.0 - (a - b).abs()) < 0.03;
    let mut last = 0.0;
    for (push, clip, n) in [(1.0, ClimbClip::Up, 50), (-1.0, ClimbClip::Down, 30)] {
        app.world_mut().resource_mut::<Push>().0 = push;
        for i in 0..n {
            app.update();
            let (showed, share) = shown(&app, player, animator).expect("climbs");
            let want = climb_share(clip, climbed(&app, player), LOOP_M);
            assert!(i < 2 || (showed == clip && near(share, want)), "{i}: {showed:?} {share}, wanted {clip:?} {want}");
        }
        app.world_mut().resource_mut::<Push>().0 = 0.0;
        frames(&mut app, 3);
        let still = shown(&app, player, animator).expect("climbs");
        frames(&mut app, 20);
        assert_eq!((still.0, shown(&app, player, animator)), (clip, Some(still)), "still: it holds");
        assert!((climbed(&app, player) - last).abs() > 0.5);
        last = climbed(&app, player);
    }
    // Down again and off at the end.
    app.world_mut().resource_mut::<Push>().0 = -1.0;
    frames(&mut app, 90);
    assert!(app.world().get::<Carried>(player).is_none() && shown(&app, player, animator).is_none(), "the montage ends with the ladder");
    assert_eq!(stance(&app, player), Stance::Sheathed, "nothing is drawn again");
    app.world_mut().resource_mut::<Push>().0 = 0.0;
    press_f(&mut app);
    assert_eq!(stance(&app, player), Stance::Drawn, "but the player may");
}

#[test]
fn a_dead_climber_lets_go() {
    let (mut app, player, animator) = at_the_foot("Some(\"scale\")");
    get_on(&mut app, player);
    app.world_mut().resource_mut::<Push>().0 = 1.0;
    frames(&mut app, 60);
    app.world_mut().resource_mut::<Push>().0 = 0.0;
    let from = app.world().get::<ActionBody>(player).expect("a body").loco.position;
    app.world_mut().entity_mut(player).insert(sf_death_bevy::Dead);
    frames(&mut app, 60);
    let to: WorldPos = app.world().get::<ActionBody>(player).expect("a body").loco.position;
    assert!(app.world().get::<Carried>(player).is_none() && from.delta_f32(to).y.abs() > 0.9, "it falls");
    assert!(shown(&app, player, animator).is_none());
}

#[test]
fn a_ladder_without_the_clip_leaves_the_pose() {
    for (clips, logged) in [("None", 0), ("Some(\"rope\")", 1)] {
        let (mut app, player, animator) = at_the_foot(clips);
        get_on(&mut app, player);
        assert!(shown(&app, player, animator).is_none());
        assert_eq!(app.world().resource::<NoClimb>().0.len(), logged);
    }
}

/// [`PutAway`] on every stance: nothing when away; drawn or half drawn with the weapon in hand, the sheathe clip; before the
/// draw reached the weapon, at once.
#[test]
fn put_away_from_every_stance() {
    use sf_character::{Readiness, ReadyChange, ReadyClip};
    let clip = ReadyClip::new(0.2, 0.5);
    let (mut app, player) = armed_with(|_| {});
    let drawing = |t: f32| {
        let mut c = ReadyChange::start(Readiness::Drawn, clip);
        c.advance(t);
        Stance::Changing(c)
    };
    for (from, at_once) in [(Stance::Sheathed, true), (Stance::Drawn, true), (drawing(0.1), true), (drawing(0.3), true)] {
        *app.world_mut().get_mut::<Stance>(player).expect("armed") = from;
        app.world_mut().write_message(PutAway);
        frames(&mut app, 2);
        // The fixture has no sheathe clip: it is away at once.
        assert_eq!(stance(&app, player) == Stance::Sheathed, at_once, "{from:?}");
    }
    let sheathing = Stance::Changing(ReadyChange::start(Readiness::Sheathed, clip));
    *app.world_mut().get_mut::<Stance>(player).expect("armed") = sheathing;
    app.world_mut().write_message(PutAway);
    app.update();
    assert!(matches!(stance(&app, player), Stance::Changing(c) if c.to == Readiness::Sheathed), "it goes on");
}
