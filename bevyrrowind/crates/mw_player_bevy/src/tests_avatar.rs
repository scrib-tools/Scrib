//! The player avatar (action.md A2 slice 2): spawn, locomotion feed, traversal slot. Sanity only.

use std::sync::Arc;
use std::time::Duration;

use bevy_time::TimeUpdateStrategy;
use sf_action::{SlotKey, Tick, WarpOutput};
use sf_anim::fixtures::{biped, gait, sampled};
use sf_anim::{ClipRules, CookSettings, Looping, RootPose, cook_clip};
use sf_anim_bevy::{AnimAsset, AnimTier, Animator};
use sf_anim_graph::{CompileSource, compile_str};
use sf_bake::ProductKey;
use sf_controller::CharacterFrame;
use sf_controller_bevy::ControllerSettings;

use super::*;
use crate::avatar::{AirDebounce, AvatarSlots, PlayerFeed};
use crate::tests::{Statics, action, app, mock};

/// Every clip reference cooks the same short walk cycle.
struct Clips(Clip);

impl CompileSource for Clips {
    fn clip(&mut self, reference: &str) -> Result<(ProductKey, Clip), String> {
        Ok((ProductKey::new("anim.cook", reference), self.0.clone()))
    }
    fn subgraph(&mut self, _: &str) -> Result<sf_anim_graph::asset::GraphAsset, String> {
        Err("none".into())
    }
}

/// The short walk cycle every fixture clip is.
fn walk_clip(skeleton: &Skeleton) -> Clip {
    let src = gait(skeleton, "walk", 1.0, 1.4, 0.5, 0.6, &[("thigh_l", "foot_l", 0.0), ("thigh_r", "foot_r", 0.5)]);
    let rules = ClipRules { looping: Looping::Whole, ..ClipRules::default() };
    cook_clip(skeleton, &src, &rules, &CookSettings::default()).unwrap()
}

/// A graph with the humanoid's montage slot and the waist mantle as a slot clip.
pub(crate) fn asset() -> Arc<AnimAsset> {
    let skeleton = biped();
    let clip = walk_clip(&skeleton);
    let ron = r#"(
        params: [(name: "moving", kind: Bool(false)), (name: "on_ground", kind: Bool(true)), (name: "jumping", kind: Bool(false)), (name: "swimming", kind: Bool(false)),
            (name: "way_gone", kind: Float(0.0)), (name: "way_left", kind: Float(-1000.0))],
        clips: {"walk": (source: "walk"), "traverse.mantle.waist": (source: "climb"),
                "attack.sword_1h.light1": (source: "a1"), "attack.sword_1h.light1_rec": (source: "a1r"),
                "seat.chair.b48.enter.front": (source: "se"), "seat.chair.b48.exit.front": (source: "sx"), "use.drink": (source: "dr")},
        nodes: {"walk": Clip(clip: "walk"), "full_slot": Slot(slot: "full", input: "walk", group: None, mask: None),
                "upper_slot": Slot(slot: "upper", input: "full_slot", group: None, mask: None)},
        layers: [(node: "upper_slot")],
        slot_clips: ["traverse.mantle.waist", "attack.sword_1h.light1", "attack.sword_1h.light1_rec",
                     "seat.chair.b48.enter.front", "seat.chair.b48.exit.front", "use.drink"],
    )"#;
    let graph = compile_str("avatar", ron, &skeleton, &mut Clips(clip.clone())).unwrap();
    let clips = graph.clips.iter().map(|_| Arc::new(clip.clone())).collect();
    Arc::new(AnimAsset::new(Arc::new(skeleton), Arc::new(graph), clips).unwrap())
}

#[test]
fn dressed_spawn_puts_the_player_record_under_the_body_and_no_capsule_mesh() {
    let mut world = World::new();
    let root = world.spawn_empty().id();
    let visual = PlayerVisual { capsule: Handle::default(), nose: Handle::default(), material: Handle::default() };
    let keymap = mw_controls_bevy::keymap();
    let body = {
        let mut commands = world.commands();
        spawn_body(&mut commands, &visual, &keymap, (WorldPos::ORIGIN, 0.0), root, true)
    };
    world.flush();
    let mut q = world.query_filtered::<(&ChildOf, &sf_character_bevy::Character), With<mw_game_core::player::PlayerAvatar>>();
    let avatars: Vec<_> = q.iter(&world).filter(|(p, _)| p.parent() == body).collect();
    assert_eq!(avatars.len(), 1, "one avatar under the body");
    let sf_character_bevy::Character::Record { id, .. } = avatars[0].1 else { panic!("a record character") };
    assert_eq!(id.as_str(), "player");
    let mut meshes = world.query::<(&ChildOf, &Mesh3d)>();
    assert_eq!(meshes.iter(&world).filter(|(p, _)| p.parent() == body).count(), 0, "no capsule mesh");
    assert!(world.get::<PlayerFeed>(body).is_some());
}

#[test]
fn walking_feeds_the_graph_motion() {
    let (mut app, player) = app(60);
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .add_systems(PostUpdate, avatar::feed::<Statics>);
    let animator = app.world_mut().spawn((Animator::new(asset()), Transform::default())).id();
    let mut feed = PlayerFeed::default();
    feed.animator = Some(animator);
    app.world_mut().entity_mut(player).insert((PlayerBody, feed));
    let stick = action(&mut app, PlayerAction::Stick);
    mock(&mut app, stick, Vec2::Y);
    for _ in 0..60 {
        app.update();
    }
    let a = app.world().get::<Animator>(animator).unwrap();
    let v = a.drive.velocity;
    println!("drive velocity after 1 s walking: {v:?}");
    assert!(v.is_finite() && v.z > 0.5, "moving forward in the character frame: {v:?}");
}

/// The player's body is fed the way it has gone and has left as the walkers are, for the first and last step of its walk.
#[test]
fn the_player_is_fed_the_way_gone_and_the_way_left() {
    let (mut app, player) = app(60);
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .add_systems(PostUpdate, avatar::feed::<Statics>);
    let animator = app.world_mut().spawn((Animator::new(asset()), Transform::default())).id();
    let mut feed = PlayerFeed::default();
    feed.animator = Some(animator);
    app.world_mut().entity_mut(player).insert((PlayerBody, feed));
    let stick = action(&mut app, PlayerAction::Stick);
    let mut run = |to: Vec2, frames: usize| -> Vec<(Vec3, f32, f32)> {
        mock(&mut app, stick, to);
        (0..frames)
            .map(|_| {
                app.update();
                let a = app.world().get::<Animator>(animator).unwrap();
                let get = |name: &str| a.instance.params.get(a.param(name).unwrap())[0];
                (app.world().get::<Transform>(player).unwrap().translation.with_y(0.0), get("way_gone"), get("way_left"))
            })
            .collect()
    };
    let from = run(Vec2::ZERO, 60).last().unwrap().0;
    let go = run(Vec2::Y, 60);
    let last = go.last().unwrap();
    assert!((last.1 - last.0.distance(from)).abs() < 0.02 && last.2 < -500.0, "{last:?} from {from}");
    let stop = run(Vec2::ZERO, 90);
    let end = stop.last().unwrap();
    assert_eq!(end.1.to_bits(), 0.0f32.to_bits(), "it stands");
    // From the third frame on: the first ones may be drawn before the tick has heard of the stop.
    for f in &stop[3..] {
        assert!((f.2 + f.0.distance(end.0)).abs() < 0.01, "{f:?}, it stops at {end:?}");
    }
}

#[test]
fn mantle_progress_plays_the_slot_then_hands_back() {
    let mut animator = Animator::new(asset());
    let slot = animator.asset.graph.slot("full").expect("full slot");
    let mut feed = PlayerFeed::default();
    let mut character = ActionCharacter::new(PLAYER_CHARACTER, ActionState::new(RuleKey::of("loco")), CharacterParams::default());
    character.output.slot = Some(SlotKey::of("traverse.mantle.waist"));
    for tick in 0..12u32 {
        #[allow(clippy::cast_precision_loss, reason = "small")]
        let progress = tick as f32 / 60.0;
        character.output.tick = Tick(tick);
        character.output.warp = Some(WarpOutput { root: RootPose::IDENTITY, progress, settle: false, blend: None });
        let ticks = Some(((progress - 1.0 / 60.0).max(0.0), progress));
        avatar::traversal(&mut feed, &mut animator, &character, None, &AvatarSlots::default(), ticks, 1.0, sf_action::Layer::Full);
        animator.update(1.0 / 60.0, AnimTier::A0);
        let time = animator.instance.montage(slot).expect("the mantle plays").time;
        assert!((time - progress).abs() < 1e-3, "playhead {time} follows progress {progress}");
    }
    assert!(feed.traversal().is_some());
    character.output.warp = None;
    avatar::traversal(&mut feed, &mut animator, &character, None, &AvatarSlots::default(), None, 1.0, sf_action::Layer::Full);
    animator.update(1.0 / 60.0, AnimTier::A0);
    assert!(feed.traversal().is_none());
    assert!(animator.instance.montage(slot).is_none(), "back to locomotion");
}

/// C32: an upper-body move (a drink: a Sim move with a slot and no warp or clip progress) plays in the
/// `upper` montage slot on its slot playhead, the full-body slot stays free; a full-body move after it
/// stops the upper slot and plays in the full one.
#[test]
fn an_upper_body_move_plays_in_the_upper_slot_on_its_playhead() {
    let mut animator = Animator::new(asset());
    let (full, upper) = (animator.asset.graph.slot("full").unwrap(), animator.asset.graph.slot("upper").unwrap());
    let mut feed = PlayerFeed::default();
    let mut character = ActionCharacter::new(PLAYER_CHARACTER, ActionState::new(RuleKey::of("drink")), CharacterParams::default());
    character.output.slot = Some(SlotKey::of("use.drink"));
    for tick in 0..12u32 {
        #[allow(clippy::cast_precision_loss, reason = "small")]
        let playhead = tick as f32 / 60.0;
        character.output.tick = Tick(tick);
        character.output.playhead = playhead;
        avatar::traversal(&mut feed, &mut animator, &character, None, &AvatarSlots::default(), Some((0.0, 0.0)), 1.0, sf_action::Layer::Upper);
        animator.update(1.0 / 60.0, AnimTier::A0);
        let time = animator.instance.montage(upper).expect("the drink plays in the upper slot").time;
        assert!((time - playhead).abs() < 1e-3, "playhead {time} follows the slot's {playhead}");
        assert!(animator.instance.montage(full).is_none(), "the full-body slot stays on locomotion");
    }
    // A mantle next: the upper slot stops, the full one plays it.
    character.state.started = Tick(20);
    character.output.slot = Some(SlotKey::of("traverse.mantle.waist"));
    character.output.warp = Some(WarpOutput { root: RootPose::IDENTITY, progress: 0.0, settle: false, blend: None });
    avatar::traversal(&mut feed, &mut animator, &character, None, &AvatarSlots::default(), Some((0.0, 0.0)), 1.0, sf_action::Layer::Full);
    animator.update(1.0 / 60.0, AnimTier::A0);
    assert!(animator.instance.montage(full).is_some(), "the mantle plays in the full slot");
    assert!(animator.instance.montage(upper).is_none(), "the drink stopped");
}

/// C8b: a draw is two upper-body clips, the second one frame long and held: its montage starts at its own 0 and stays,
/// showing that frame, for as long as the move does; the loose takes over from it.
#[test]
fn a_held_draw_stays_on_its_last_frame_until_the_loose() {
    let base = asset();
    let frame = |c: &ClipRules| cook_clip(&base.skeleton, &gait(&base.skeleton, "walk", 1.0, 1.4, 0.5, 0.6, &[("thigh_l", "foot_l", 0.0), ("thigh_r", "foot_r", 0.5)]), c, &CookSettings::default()).unwrap();
    let mut one = frame(&ClipRules { range: Some((0.25, 0.25)), looping: Looping::Once, ..ClipRules::default() });
    assert!(one.duration < 1e-3, "one frame: {}", one.duration);
    let held = usize::from(base.graph.slot_clip("attack.sword_1h.light1_rec").unwrap());
    let mut clips = base.clips.clone();
    // The graph was compiled with the walk's curves: the frame has them too.
    one.curves.clone_from(&clips[held].curves);
    one.curves.iter_mut().for_each(|c| c.values.truncate(1));
    clips[held] = Arc::new(one);
    let asset = AnimAsset::new(base.skeleton.clone(), base.graph.clone(), clips).unwrap();
    let mut animator = Animator::new(Arc::new(asset));
    let upper = animator.asset.graph.slot("upper").unwrap();
    let slots = AvatarSlots::new(["attack.sword_1h.light1", "attack.sword_1h.light1_rec", "use.drink"].map(str::to_owned), []);
    let mut feed = PlayerFeed::default();
    let mut character = ActionCharacter::new(PLAYER_CHARACTER, ActionState::new(RuleKey::of("draw")), CharacterParams::default());
    let mut show = |character: &mut ActionCharacter, slot: &str, chain: u8, playhead: f32| {
        (character.output.slot, character.output.chain, character.output.playhead) = (Some(SlotKey::of(slot)), chain, playhead);
        avatar::traversal(&mut feed, &mut animator, character, None, &slots, None, 1.0, sf_action::Layer::Upper);
        animator.update(1.0 / 60.0, AnimTier::A0);
        animator.instance.montage(upper).map(|m| (m.id, m.time))
    };
    let bent = show(&mut character, "attack.sword_1h.light1", 0, 0.5).expect("the draw plays");
    let first = show(&mut character, "attack.sword_1h.light1_rec", 1, 0.0).expect("the hold plays");
    assert_ne!(first.0, bent.0);
    for tick in 1..180u8 {
        assert_eq!(show(&mut character, "attack.sword_1h.light1_rec", 1, f32::from(tick) / 60.0), Some(first), "tick {tick}");
    }
    character.state.started = Tick(200);
    let loose = show(&mut character, "use.drink", 0, 0.1).expect("the loose plays");
    assert!(loose.0 != first.0 && (loose.1 - 0.1).abs() < 1e-3, "{loose:?}");
}

/// `AN26c2`: a seat rule's slot plays the clip the character's aliases bind it to; a rebound alias
/// restarts the play; with no aliases the rule slot has no clip and nothing plays.
/// A procedural enter (`WarpOutput::blend`, no enter clip) plays the loop's bound clip from its first tick and the
/// hold carries it on without a new play; the procedural exit stops it (blending out) and hands back to locomotion.
#[test]
fn a_procedural_enter_shows_the_loop_and_the_exit_blends_it_out() {
    const POSE: &str = "seat.chair.b48.exit.front";
    let mut animator = Animator::new(asset());
    let slot = animator.asset.graph.slot("full").expect("full slot");
    let slots = AvatarSlots::new(player_slots().into_iter().chain([POSE.to_owned()]), []);
    let (enter, held, exit) = (SlotKey::of("interact.sit.enter"), SlotKey::of("interact.sit.loop"), SlotKey::of("interact.sit.exit"));
    let mut aliases = sf_action::SlotAliases::new();
    aliases.bind(held, SlotKey::of(POSE));
    let mut feed = PlayerFeed::default();
    let mut character = ActionCharacter::new(PLAYER_CHARACTER, ActionState::new(RuleKey::of("interact.sit.enter")), CharacterParams::default());
    let play = |feed: &mut PlayerFeed, animator: &mut Animator, character: &mut ActionCharacter, rule: &str, key, blend, tick: u32| {
        #[allow(clippy::cast_precision_loss, reason = "small")]
        let progress = tick as f32 / 60.0;
        character.output.rule = RuleKey::of(rule);
        character.output.slot = Some(key);
        character.output.tick = Tick(tick);
        character.output.warp = Some(WarpOutput { root: RootPose::IDENTITY, progress, settle: false, blend });
        avatar::traversal(feed, animator, character, Some(&aliases), &slots, Some((progress, progress)), 1.0, sf_action::Layer::Full);
        animator.update(1.0 / 60.0, AnimTier::A0);
    };
    let shown = Some(sf_action::PoseBlend { show: Some(held), secs: 0.8 });
    for tick in 0..6 {
        play(&mut feed, &mut animator, &mut character, "interact.sit.enter", enter, shown, tick);
        let time = animator.instance.montage(slot).map(|m| m.time);
        assert!(time.is_some_and(|t| t < 1e-4), "the loop plays from the enter's first tick, held on its first frame: {time:?}");
        assert_eq!((feed.traversal(), feed.traversal_clip()), (Some(held), Some(SlotKey::of(POSE))));
    }
    let id = animator.instance.montage(slot).map(|m| m.id);
    character.state.started = Tick(6);
    play(&mut feed, &mut animator, &mut character, "interact.sit.loop", held, None, 6);
    assert_eq!(animator.instance.montage(slot).map(|m| m.id), id, "the hold carries the shown loop on: no new play");
    character.state.started = Tick(7);
    play(&mut feed, &mut animator, &mut character, "interact.sit.exit", exit, Some(sf_action::PoseBlend { show: None, secs: 0.8 }), 7);
    assert!(feed.traversal().is_none(), "the procedural exit hands back to locomotion");
}

#[test]
fn an_aliased_seat_slot_plays_its_bound_clip() {
    const FRONT: &str = "seat.chair.b48.enter.front";
    const OTHER: &str = "seat.chair.b48.exit.front";
    let mut animator = Animator::new(asset());
    let slot = animator.asset.graph.slot("full").expect("full slot");
    let slots = AvatarSlots::new(player_slots().into_iter().chain([FRONT.to_owned(), OTHER.to_owned()]), []);
    let enter = SlotKey::of("interact.sit.enter");
    let mut aliases = sf_action::SlotAliases::new();
    aliases.bind(enter, SlotKey::of(FRONT));
    let mut feed = PlayerFeed::default();
    let mut character = ActionCharacter::new(PLAYER_CHARACTER, ActionState::new(RuleKey::of("loco")), CharacterParams::default());
    character.output.slot = Some(enter);
    let mut step = |feed: &mut PlayerFeed, animator: &mut Animator, aliases: Option<&sf_action::SlotAliases>, tick: u32| {
        #[allow(clippy::cast_precision_loss, reason = "small")]
        let progress = tick as f32 / 60.0;
        character.output.tick = Tick(tick);
        character.output.warp = Some(WarpOutput { root: RootPose::IDENTITY, progress, settle: false, blend: None });
        avatar::traversal(feed, animator, &character, aliases, &slots, Some((progress, progress)), 1.0, sf_action::Layer::Full);
        animator.update(1.0 / 60.0, AnimTier::A0);
        progress
    };
    for tick in 0..8u32 {
        let progress = step(&mut feed, &mut animator, Some(&aliases), tick);
        let time = animator.instance.montage(slot).expect("the seat enter plays").time;
        assert!((time - progress).abs() < 1e-3, "playhead {time} follows progress {progress}");
        assert_eq!(feed.traversal(), Some(enter), "the feed reports the rule slot");
        assert_eq!(feed.traversal_clip(), Some(SlotKey::of(FRONT)));
    }
    aliases.bind(enter, SlotKey::of(OTHER));
    step(&mut feed, &mut animator, Some(&aliases), 8);
    assert!(animator.instance.montage(slot).is_some(), "the rebound clip plays");
    assert_eq!(feed.traversal(), Some(enter), "still the rule slot");
    assert_eq!(feed.traversal_clip(), Some(SlotKey::of(OTHER)), "a rebound alias restarts the play");

    let mut fresh = PlayerFeed::default();
    let mut bare = Animator::new(asset());
    step(&mut fresh, &mut bare, None, 0);
    assert!(fresh.traversal().is_none(), "no aliases: interact.sit.enter has no clip");
    assert!(bare.instance.montage(slot).is_none());
}

/// `AN26c2`: a baked seat clip is timed and rooted under its own name, so the seat rule's slot
/// reaches both through the character's aliases (`sf_action::Aliased`); a `loop` clip loops.
#[test]
fn seat_clips_answer_the_aliased_seat_slot() {
    use sf_action::{Aliased, SlotAliases, SlotSource};
    const ENTER: &str = "seat.chair.b48.enter.left";
    const LOOP: &str = "seat.chair.b48.loop";
    let families = tests_pose_families::base_families();
    assert!(is_pose_clip(ENTER, &families));
    assert!(!is_pose_clip("traverse.mantle.waist", &families));
    // Every pose family the defs name loads, batch and unbanded names too; fidgets and unknown families do not.
    for name in ["bed.lie.b52.auto.exit.left", "seat.bed_edge.b52.loop", "counter.bar.enter", "lean.wall.loop"] {
        assert!(is_pose_clip(name, &families), "{name}");
    }
    for name in ["seat.chair.b48.loop.fidget", "lean.post.loop", "life.bow"] {
        assert!(!is_pose_clip(name, &families), "{name}");
    }
    // A table station leans with the bar's clips; a counter never sits with a chair's.
    let sets = pose_clip_sets(["seat.chair.b48.loop", "counter.bar.loop"], &families);
    assert_eq!(sets.resolve_chain("counter.table", 84).and_then(sf_interaction_bevy::SeatSet::seated), Some(SlotKey::of("counter.bar.loop")));
    assert!(sets.resolve_chain("lean.wall", 0).is_none(), "no wall clips: no lean, never a chair's sit");
    let clip = Arc::new(walk_clip(&biped()));
    let clips = [SlotClip { slot: ENTER.into(), clip: clip.clone() }, SlotClip { slot: LOOP.into(), clip: clip.clone() }];
    let enter = SlotKey::of("interact.sit.enter");
    let mut aliases = SlotAliases::new();
    aliases.bind(enter, SlotKey::of(ENTER));

    let with = rules(&clips, None);
    let seen = Aliased { base: &*with.slots, aliases: &aliases };
    let info = seen.slot(enter).expect("the aliased seat slot has a SlotInfo");
    assert_eq!(info.length, Some(sf_action::ClockTime::from_secs(clip.duration)));
    let root = seen.root(enter).expect("the aliased seat slot has a root path");
    assert!((root.duration() - clip.duration).abs() < 1e-6, "root {} vs clip {}", root.duration(), clip.duration);
    assert_eq!(with.slots.slot(SlotKey::of(LOOP)).expect("the loop clip is timed").length, None, "a loop clip loops");

    let without = rules(&[], None);
    let seen = Aliased { base: &*without.slots, aliases: &aliases };
    assert!(seen.slot(enter).is_none() && seen.root(enter).is_none(), "no baked clip: the seat slot answers None");
}

#[test]
fn air_debounce_ignores_step_misses_and_reports_launches_and_falls() {
    const G: f32 = 9.8;
    for fps in [30.0_f32, 60.0, 144.0] {
        let dt = 1.0 / fps;
        // A step-down miss: a few frames without ground, barely moving down.
        let mut d = AirDebounce::default();
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a few frames")]
        let n = ((0.05 * fps).round() as usize).max(1);
        let blip: Vec<_> = (0..n).map(|_| d.on_ground(false, false, -0.3, dt)).collect();
        assert!(blip.iter().all(|&g| g), "{fps} fps: a short miss stays grounded");
        assert!(d.on_ground(true, false, 0.0, dt));
        // Walking off a ledge: free fall, airborne once past the grace or the fall speed.
        let mut d = AirDebounce::default();
        let mut t = 0.0;
        while d.on_ground(false, false, -G * t, dt) {
            t += dt;
            assert!(t < 1.0, "{fps} fps: a fall leaves the ground");
        }
        println!("{fps} fps: unlaunched fall reported after {t:.3} s");
        assert!(!d.on_ground(false, false, -0.1, dt), "{fps} fps: airborne holds until touchdown");
        assert!(d.on_ground(true, false, -3.0, dt), "{fps} fps: touchdown reports grounded at once");
        // A launch leaves the ground on its first frame.
        let mut d = AirDebounce::default();
        assert!(!d.on_ground(false, true, 4.0, dt), "{fps} fps: a launch is airborne at once");
    }
}

/// One frame of the air feed: the mover's ground, what the graph got, the feet height.
#[derive(Clone, Copy, Debug)]
struct AirFrame {
    grounded: bool,
    on_ground: bool,
    jumping: bool,
    feet: Vec3,
}

/// The game's player feeding the test graph, teleported to `at` (else the level's start) and
/// settled for 0.5 s; then `secs` of frames with the stick at `stick`, pressing Jump for the
/// first 0.1 s when `jump`.
fn air_run(at: Option<Vec3>, stick: Vec2, jump: bool, secs: f32) -> Vec<AirFrame> {
    let (mut app, player) = app(60);
    app.add_systems(PostUpdate, avatar::feed::<Statics>);
    let animator = app.world_mut().spawn((Animator::new(asset()), Transform::default())).id();
    let mut feed = PlayerFeed::default();
    feed.animator = Some(animator);
    app.world_mut().entity_mut(player).insert((PlayerBody, feed));
    if let Some(at) = at {
        app.world_mut().get_mut::<ActionBody>(player).unwrap().teleport(WorldPos::from_f64(at.as_dvec3()), 0.0);
    }
    for _ in 0..30 {
        app.update();
    }
    let frame = |app: &App| {
        let body = app.world().get::<ActionBody>(player).unwrap();
        let a = app.world().get::<Animator>(animator).unwrap();
        let get = |name: &str| a.instance.params.get(a.param(name).expect("param"))[0] > 0.5;
        AirFrame {
            grounded: body.loco.grounded.is_some(),
            on_ground: get(mw_graphs::names::params::ON_GROUND),
            jumping: get(mw_graphs::names::params::JUMPING),
            feet: WorldPos::ORIGIN.delta_f32(body.loco.position),
        }
    };
    let stick_e = action(&mut app, PlayerAction::Stick);
    if stick != Vec2::ZERO {
        mock(&mut app, stick_e, stick);
    }
    let jump_e = action(&mut app, PlayerAction::Button(ActionClass::Jump));
    let mut frames = vec![frame(&app)];
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a few hundred frames")]
    let n = (secs * 60.0).round() as usize;
    for i in 0..n {
        if jump && i == 0 {
            mock(&mut app, jump_e, true);
        }
        if jump && i == 6 {
            app.world_mut().entity_mut(jump_e).remove::<ActionMock>();
        }
        app.update();
        frames.push(frame(&app));
    }
    frames
}

/// Down `level-flat-slopes`' steep stairs (0.25 m rises) and off its 2 m plateau, at the
/// default gait. Sanity: the stairs never leave the ground in the graph, the ledge falls (not a
/// take-off) and lands. Ground misses and the fall delay are printed.
#[test]
fn small_steps_stay_grounded_and_a_ledge_falls_without_take_off() {
    let stairs = air_run(Some(Vec3::new(15.0, 2.0, -6.5)), Vec2::Y, false, 2.0);
    let (first, last) = (stairs[0].feet, stairs[stairs.len() - 1].feet);
    let misses = stairs.iter().filter(|f| !f.grounded).count();
    println!(
        "steep stairs: {:.2} m down over {:.2} m in 2 s, {misses} frames without mover ground",
        first.y - last.y,
        last.z - first.z
    );
    assert!(first.y - last.y > 1.5, "went down the stairs: {first} -> {last}");
    assert!(stairs.iter().all(|f| f.on_ground && !f.jumping), "small steps stay grounded in the graph");

    let ledge = air_run(Some(Vec3::new(-9.0, 2.0, -6.5)), Vec2::Y, false, 2.0);
    let left = ledge.iter().position(|f| !f.grounded).expect("leaves the plateau");
    let fell = ledge.iter().position(|f| !f.on_ground).expect("falls in the graph");
    println!("2 m ledge: mover airborne at frame {left}, graph airborne at frame {fell}");
    assert!(ledge.iter().all(|f| !f.jumping), "a fall is not a jump");
    let end = ledge[ledge.len() - 1];
    assert!(end.on_ground && end.feet.y < 0.1, "lands on the floor: {end:?}");
}

/// A jump on flat ground: `jumping` and airborne on the launch frame, both clear at touchdown.
#[test]
fn a_jump_flags_jumping_with_the_launch_and_clears_on_touchdown() {
    let frames = air_run(None, Vec2::ZERO, true, 1.5);
    let launch = frames.iter().position(|f| !f.grounded).expect("the jump leaves the ground");
    let f = frames[launch];
    assert!(f.jumping && !f.on_ground, "launch frame: {f:?}");
    let land = launch + frames[launch..].iter().position(|f| f.grounded).expect("lands");
    println!("jump: launch frame {launch}, touchdown frame {land}");
    assert!(frames[launch..land].iter().all(|f| f.jumping && !f.on_ground), "JUMP, never FALL, in the air");
    assert!(frames[land..].iter().all(|f| f.on_ground && !f.jumping), "grounded after touchdown");
}

/// SW-6 (swimming.md): the graph's `swimming` reads true the tick the body is in `Swim`, and
/// false again back on `Ground`.
#[test]
fn the_graph_swims_with_the_body() {
    use sf_controller::MoverMode;
    let (mut app, player) = app(60);
    app.add_systems(PostUpdate, avatar::feed::<Statics>);
    let animator = app.world_mut().spawn((Animator::new(asset()), Transform::default())).id();
    let mut feed = PlayerFeed::default();
    feed.animator = Some(animator);
    app.world_mut().entity_mut(player).insert((PlayerBody, feed));
    for _ in 0..30 {
        app.update();
    }
    let swimming = |app: &App| {
        let a = app.world().get::<Animator>(animator).unwrap();
        a.instance.params.get(a.param(mw_graphs::names::params::SWIMMING).expect("param"))[0] > 0.5
    };
    let set_mode = |app: &mut App, mode: MoverMode| app.world_mut().get_mut::<ActionBody>(player).unwrap().loco.mode = mode;
    assert!(!swimming(&app), "dry on land");
    set_mode(&mut app, MoverMode::Swim { surface: 1.0 });
    app.update();
    assert!(swimming(&app), "swims the tick the body is in Swim");
    set_mode(&mut app, MoverMode::Ground);
    app.update();
    assert!(!swimming(&app), "dry again back on Ground");
}

/// A Clip move's chain (attack, then recovery): each slot plays from the chain progress minus
/// the clips before it, and the montage hands back when the move ends.
#[test]
fn a_clip_chain_plays_each_slot_from_its_own_start() {
    use sf_action::ClipOutput;
    let mut animator = Animator::new(asset());
    let slot = animator.asset.graph.slot("full").expect("full slot");
    let slots = AvatarSlots::new(
        ["attack.sword_1h.light1".to_owned(), "attack.sword_1h.light1_rec".to_owned()],
        [("attack.sword_1h.light1".to_owned(), 0.1)],
    );
    let mut feed = PlayerFeed::default();
    let mut character = ActionCharacter::new(PLAYER_CHARACTER, ActionState::new(RuleKey::of("loco")), CharacterParams::default());
    character.output.rule = RuleKey::of("sword_1h.light1");
    for tick in 0..12u32 {
        #[allow(clippy::cast_precision_loss, reason = "small")]
        let progress = tick as f32 / 60.0;
        let (key, chain, local) =
            if progress < 0.1 { ("attack.sword_1h.light1", 0, progress) } else { ("attack.sword_1h.light1_rec", 1, progress - 0.1) };
        character.output.tick = Tick(tick);
        character.output.slot = Some(SlotKey::of(key));
        character.output.chain = chain;
        character.output.clip = Some(ClipOutput { delta: Vec3::ZERO, yaw: 0.0, progress });
        avatar::traversal(&mut feed, &mut animator, &character, None, &slots, Some((progress, progress)), 1.0, sf_action::Layer::Full);
        animator.update(1.0 / 60.0, AnimTier::A0);
        let time = animator.instance.montage(slot).expect("the attack plays").time;
        assert!((time - local).abs() < 1e-3, "{key}: playhead {time} vs {local}");
        assert_eq!(feed.traversal(), Some(SlotKey::of(key)));
    }
    character.output.clip = None;
    avatar::traversal(&mut feed, &mut animator, &character, None, &slots, None, 1.0, sf_action::Layer::Full);
    animator.update(1.0 / 60.0, AnimTier::A0);
    assert!(feed.traversal().is_none());
}

/// Regression (AL-11, owner 2026-10-30): the wall brace never ran in game because its gate
/// required `ActionOutput::slot` to be `None`, and the base locomotion rule always carries its
/// `loco.move` slot. Walking on the real player rules keeps the brace live; a Clip move or a
/// warp turns it off.
#[test]
fn the_wall_brace_runs_in_plain_locomotion_and_not_under_a_clip_move() {
    use sf_action::ClipOutput;
    let (mut app, player) = app(60);
    let stick = action(&mut app, PlayerAction::Stick);
    mock(&mut app, stick, Vec2::Y);
    for _ in 0..60 {
        app.update();
    }
    let body = app.world().get::<ActionBody>(player).unwrap().clone();
    let mut character = app.world().get::<ActionCharacter>(player).unwrap().clone();
    assert!(body.loco.grounded.is_some(), "walking on the flat start");
    assert!(character.output.slot.is_some(), "the locomotion rule has a slot (the old gate's mistake)");
    assert!(grip::brace_active(&body, &character), "plain locomotion: the brace may run");
    character.output.clip = Some(ClipOutput { delta: Vec3::ZERO, yaw: 0.0, progress: 0.1 });
    assert!(!grip::brace_active(&body, &character), "a Clip move owns the arms");
    character.output.clip = None;
    character.output.warp = Some(WarpOutput { root: RootPose::IDENTITY, progress: 0.1, settle: false, blend: None });
    assert!(!grip::brace_active(&body, &character), "a warp (mantle) owns the arms");
}

/// FP-1 (superfargoth first-person.md): the camera's view lays the avatar out by role through the
/// real systems (camera rig, `first_person`, the character layer sync), headless: third person
/// draws every part on the avatar's layers, first person moves the head to the shadow-only layer and keeps body,
/// arms and held items, and switching back restores them; with the view model on (FP-2) arms and
/// held items go shadow only and their view copies take the avatar's layers. No rendering is judged.
#[test]
fn switching_first_and_third_person_relayers_the_avatar_by_role() {
    use bevy_camera::visibility::RenderLayers;
    use sf_camera::ViewChoice;
    use sf_camera_bevy::{PlayerCamera, SfCameraPlugin};
    use sf_character_bevy::{PartRole, RoleLayers, SfCharacterPlugin, ShadowLayers, ViewCopy, ViewRole};
    let keymap = mw_controls_bevy::keymap();
    let (mut app, player) = tests::app_setup(60, &keymap, |app| {
        app.add_plugins((AssetPlugin::default(), SfCameraPlugin::<Statics>::default(), SfCharacterPlugin))
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .init_asset::<bevy_mesh::skinning::SkinnedMeshInverseBindposes>();
        avatar::add_first_person(app);
    });
    // The worldspace's content and shadow-only layers (`WorldspaceLayers`, as the worldspace push writes them).
    let (ws, shadow) = (RenderLayers::layer(1), RenderLayers::layer(2));
    let avatar = app.world_mut().spawn((avatar::avatar_bundle(), ws.clone(), ShadowLayers(shadow.clone()), ChildOf(player))).id();
    let parts = ViewRole::ALL.map(|role| app.world_mut().spawn((PartRole(role), Mesh3d::default(), ChildOf(avatar))).id());
    let cam = app.world_mut().spawn((PlayerCamera::new(player), Transform::default())).id();
    let layers = |app: &App| parts.map(|p| app.world().get::<RenderLayers>(p).cloned().unwrap_or_default());
    let shown = |app: &App| *app.world().get::<Visibility>(avatar).unwrap();
    for _ in 0..3 {
        app.update();
    }
    assert_eq!(app.world().get::<PlayerCamera>(cam).unwrap().pose().map(|p| p.view), Some(ViewChoice::ThirdPerson));
    assert_eq!(layers(&app), [ws.clone(), ws.clone(), ws.clone(), ws.clone()], "third person: body, head, arms, held");
    assert_eq!(shown(&app), Visibility::Inherited);

    app.world_mut().get_mut::<PlayerCamera>(cam).unwrap().set_view(ViewChoice::FirstPerson);
    app.update();
    assert_eq!(app.world().get::<RoleLayers>(avatar), Some(&RoleLayers::first_person(false)));
    assert_eq!(layers(&app), [ws.clone(), shadow.clone(), ws.clone(), ws.clone()], "first person: the head shadow-only, the rest drawn");
    assert_eq!(shown(&app), Visibility::Inherited, "the avatar is no longer hidden whole in first person");
    let copies = |app: &mut App| {
        let mut q = app.world_mut().query::<(&ViewCopy, &RenderLayers)>();
        let mut v: Vec<_> = q.iter(app.world()).map(|(c, l)| (c.source, l.clone())).collect();
        v.sort_by_key(|(e, _)| *e);
        v
    };
    assert!(copies(&mut app).is_empty(), "no view copies while the view model is off (the default)");

    app.world_mut().get_mut::<PlayerCamera>(cam).unwrap().settings.view_model = true;
    app.update();
    assert_eq!(app.world().get::<RoleLayers>(avatar), Some(&RoleLayers::first_person(true)));
    assert_eq!(layers(&app), [ws.clone(), shadow.clone(), shadow.clone(), shadow], "view model: head, arms and held shadow-only");
    let mut want = vec![(parts[2], ws.clone()), (parts[3], ws.clone())];
    want.sort_by_key(|(e, _)| *e);
    assert_eq!(copies(&mut app), want, "arms and held drawn as view copies on the avatar's layers");

    app.world_mut().get_mut::<PlayerCamera>(cam).unwrap().set_view(ViewChoice::ThirdPerson);
    app.update();
    assert_eq!(layers(&app), [ws.clone(), ws.clone(), ws.clone(), ws]);
    assert!(copies(&mut app).is_empty(), "third person: copies gone");
}

/// FP-2b: with the view model on, the arm part's view copy draws the view-model material derived
/// from the part's material, carrying the camera's projection (`fov_world` to `fov_body`, the
/// depth slice), and a settings change on the camera reaches it. Headless; no rendering judged.
#[test]
fn view_copy_material_follows_the_camera_settings() {
    use sf_camera::{ViewChoice, ViewModelProjection};
    use sf_camera_bevy::frame::FrameRect;
    use sf_camera_bevy::{CameraFrame, PlayerCamera, SfCameraPlugin};
    use sf_character_bevy::{PartRole, SfCharacterPlugin, ViewCopy, ViewModel, ViewModelMaterial, ViewModelPlugin, ViewModelSettings, ViewRole};
    let keymap = mw_controls_bevy::keymap();
    let (mut app, player) = tests::app_setup(60, &keymap, |app| {
        app.add_plugins((AssetPlugin::default(), SfCameraPlugin::<Statics>::default(), SfCharacterPlugin))
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .init_asset::<bevy_mesh::skinning::SkinnedMeshInverseBindposes>()
            .add_plugins(ViewModelPlugin);
        avatar::add_first_person(app);
    });
    let avatar = app.world_mut().spawn((avatar::avatar_bundle(), ChildOf(player))).id();
    let skin = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial::default());
    let arm = app.world_mut().spawn((PartRole(ViewRole::Arms), Mesh3d::default(), MeshMaterial3d(skin.clone()), ChildOf(avatar))).id();
    let cam = app.world_mut().spawn((PlayerCamera::new(player), Transform::default())).id();
    {
        let mut c = app.world_mut().get_mut::<PlayerCamera>(cam).unwrap();
        c.set_view(ViewChoice::FirstPerson);
        c.settings.view_model = true;
    }
    for _ in 0..3 {
        app.update();
    }
    let drawn = |app: &mut App| -> ViewModel {
        let mut q = app.world_mut().query::<(&ViewCopy, &MeshMaterial3d<ViewModelMaterial>)>();
        let (copy, material) = q.single(app.world()).expect("one view copy, with the view-model material");
        assert_eq!(copy.source, arm);
        let m = app.world().resource::<Assets<ViewModelMaterial>>().get(&material.0).expect("derived material");
        m.extension
    };
    let want = |settings: &sf_camera::ComfortSettings| {
        let p: ViewModelProjection = settings.view_model_projection();
        ViewModel { fov_scale: p.k, depth: p.depth }
    };
    let settings = app.world().get::<PlayerCamera>(cam).unwrap().settings;
    assert!(want(&settings).fov_scale > 1.0, "fov_body narrower than fov_world by default");
    assert_eq!(drawn(&mut app), want(&settings));
    let resource = *app.world().resource::<ViewModelSettings>();
    assert_eq!(ViewModel::from(resource), want(&settings));

    // The camera's settings change (a wider body FOV, a thinner slice): the material follows.
    {
        let mut c = app.world_mut().get_mut::<PlayerCamera>(cam).unwrap();
        c.settings.fov_body = 40.0;
        c.settings.view_model_depth = 0.5;
    }
    app.update();
    let settings = app.world().get::<PlayerCamera>(cam).unwrap().settings;
    assert_eq!(drawn(&mut app), want(&settings));
    assert!((drawn(&mut app).depth - 0.5).abs() < f32::EPSILON);

    // Reading a page in the hands: the world's own projection, as the page has, and back.
    let rect = FrameRect { at: WorldPos::ORIGIN.offset(Vec3::new(0.0, 1.4, 1.0)), rotation: Quat::IDENTITY, width: 0.6, height: 0.42 };
    app.world_mut().entity_mut(cam).insert(CameraFrame { rect, fill: 0.85, ease_s: [0.2, 0.2], near: 0.5, aspect: 16.0 / 9.0 });
    for _ in 0..60 {
        app.update();
    }
    assert_eq!(drawn(&mut app), ViewModel { fov_scale: 1.0, depth: 0.0 });
    app.world_mut().entity_mut(cam).remove::<CameraFrame>();
    for _ in 0..60 {
        app.update();
    }
    assert_eq!(drawn(&mut app), want(&settings));
}

/// The view rule itself: first person by role, third person hides the whole avatar only past the
/// collision fade threshold.
#[test]
fn avatar_view_per_camera_view_and_fade() {
    use avatar::avatar_view;
    use sf_camera::ViewChoice;
    use sf_character_bevy::RoleLayers;
    for vm in [false, true] {
        assert_eq!(avatar_view(None, vm), (Visibility::Inherited, RoleLayers::world()));
        assert_eq!(avatar_view(Some((ViewChoice::FirstPerson, 1.0)), vm), (Visibility::Inherited, RoleLayers::first_person(vm)));
        assert_eq!(avatar_view(Some((ViewChoice::ThirdPerson, 0.2)), vm), (Visibility::Inherited, RoleLayers::world()));
        assert_eq!(avatar_view(Some((ViewChoice::ThirdPerson, 0.9)), vm), (Visibility::Hidden, RoleLayers::world()));
    }
}

/// An avatar with `OnStage` (the Wear view's stage) is drawn by no view of the world, shadow only, in third person too, and
/// is back when the stage goes. Headless.
#[test]
fn an_avatar_on_a_stage_is_not_drawn_in_the_world_view() {
    use bevy_camera::visibility::RenderLayers;
    use sf_camera_bevy::{PlayerCamera, SfCameraPlugin};
    use sf_character_bevy::{OnStage, PartRole, RoleLayers, SfCharacterPlugin, ShadowLayers, ViewRole};
    let keymap = mw_controls_bevy::keymap();
    let (mut app, player) = tests::app_setup(60, &keymap, |app| {
        app.add_plugins((AssetPlugin::default(), SfCameraPlugin::<Statics>::default(), SfCharacterPlugin))
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .init_asset::<bevy_mesh::skinning::SkinnedMeshInverseBindposes>();
        avatar::add_first_person(app);
    });
    let (ws, shadow) = (RenderLayers::layer(1), RenderLayers::layer(2));
    let avatar = app.world_mut().spawn((avatar::avatar_bundle(), ws.clone(), ShadowLayers(shadow.clone()), ChildOf(player))).id();
    let parts = ViewRole::ALL.map(|role| app.world_mut().spawn((PartRole(role), Mesh3d::default(), ChildOf(avatar))).id());
    app.world_mut().spawn((PlayerCamera::new(player), Transform::default()));
    let layers = |app: &App| parts.map(|p| app.world().get::<RenderLayers>(p).cloned().unwrap_or_default());
    for _ in 0..3 {
        app.update();
    }
    assert_eq!(layers(&app), [ws.clone(), ws.clone(), ws.clone(), ws.clone()], "third person, no stage: drawn");
    app.world_mut().entity_mut(avatar).insert(OnStage(RenderLayers::layer(7)));
    for _ in 0..3 {
        app.update();
    }
    assert_eq!(app.world().get::<RoleLayers>(avatar), Some(&RoleLayers::shadow_only()));
    assert_eq!(layers(&app), [shadow.clone(), shadow.clone(), shadow.clone(), shadow.clone()], "shadow only");
    assert_eq!(*app.world().get::<Visibility>(avatar).unwrap(), Visibility::Inherited);
    app.world_mut().entity_mut(avatar).remove::<OnStage>();
    for _ in 0..3 {
        app.update();
    }
    assert_eq!(layers(&app), [ws.clone(), ws.clone(), ws.clone(), ws], "the stage gone: drawn again");
}

/// [`asset`]'s walk with two legs and a `FootPlacement` op (pelvis drop, foot lock).
fn ik_asset() -> Arc<AnimAsset> {
    ik_asset_with(r#"FootPlacement(pelvis: Joint("hips"), legs: ["l", "r"])"#, 0.0)
}

/// [`ik_asset`] with `op` as its one procedural op, the knees bent by `knee` radians all the way.
pub(crate) fn ik_asset_with(op: &str, knee: f32) -> Arc<AnimAsset> {
    let skeleton = biped();
    let mut src = gait(&skeleton, "walk", 1.0, 1.4, 0.5, 0.6, &[("thigh_l", "foot_l", 0.0), ("thigh_r", "foot_r", 0.5)]);
    for shin in ["shin_l", "shin_r"].into_iter().filter(|_| knee > 0.0) {
        let bent = skeleton.rest()[skeleton.find(shin).unwrap()].rotation * Quat::from_rotation_x(knee);
        src.tracks.push(sf_anim::SourceTrack { joint: shin.into(), rotation: Some(sampled(1.0, move |_| bent)), ..Default::default() });
    }
    let rules = ClipRules { looping: Looping::Whole, ..ClipRules::default() };
    let clip = cook_clip(&skeleton, &src, &rules, &CookSettings::default()).unwrap();
    let ron = r#"(
        params: [(name: "on_ground", kind: Bool(true))],
        clips: {"walk": (source: "walk")},
        nodes: {"walk": Clip(clip: "walk")},
        layers: [(node: "walk")],
        legs: [
            (name: "l", hip: Joint("thigh_l"), knee: Joint("shin_l"), foot: Joint("foot_l")),
            (name: "r", hip: Joint("thigh_r"), knee: Joint("shin_r"), foot: Joint("foot_r")),
        ],
        procedural: [OP],
    )"#
    .replace("OP", op);
    let graph = compile_str("avatar-ik", &ron, &skeleton, &mut Clips(clip.clone())).unwrap();
    let clips = graph.clips.iter().map(|_| Arc::new(clip.clone())).collect();
    Arc::new(AnimAsset::new(Arc::new(skeleton), Arc::new(graph), clips).unwrap())
}

/// One frame of [`probe_walk`]: the drawn root, the graph's ground samples and output.
struct ProbeFrame {
    root: Vec3,
    /// The samples in the world (through the drawn frame), `None` where missing.
    samples: Vec<Option<(Vec3, Vec3)>>,
    weight: f32,
    grade: f32,
    /// World height of each foot joint minus the ramp/floor height under it.
    foot_above: [f32; 2],
    finite: bool,
}

/// `level-flat-slopes`' 20° ramp: rises toward -z from z = 0.493 (2 m over 5.495 m), 4 m wide at x = -12.
fn ramp_20_height(p: Vec3) -> f32 {
    let (start, run) = (-2.253 + 5.495 / 2.0, 5.495);
    if (p.x + 12.0).abs() > 2.0 {
        return 0.0;
    }
    ((start - p.z) / run).clamp(0.0, 1.0) * 2.0
}

/// The game's player feed (`avatar::feed` over the level's statics) on a graph with foot
/// placement, walking north from `at` with `settings`, the graph updated each frame after the
/// feed (as `AnimSystems::Evaluate`).
fn probe_walk(at: Vec3, settings: ControllerSettings, secs: f32) -> Vec<ProbeFrame> {
    let (mut app, player) = app(60);
    app.insert_resource(settings).add_systems(PostUpdate, avatar::feed::<Statics>);
    let animator = app.world_mut().spawn((Animator::new(ik_asset()), Transform::default())).id();
    let mut feed = PlayerFeed::default();
    feed.animator = Some(animator);
    app.world_mut().entity_mut(player).insert((PlayerBody, feed));
    app.world_mut().get_mut::<ActionBody>(player).unwrap().teleport(WorldPos::from_f64(at.as_dvec3()), std::f32::consts::PI);
    let stick = action(&mut app, PlayerAction::Stick);
    mock(&mut app, stick, Vec2::NEG_Y);
    let skeleton = ik_asset().skeleton.clone();
    let foot_joints = [skeleton.find("foot_l").unwrap(), skeleton.find("foot_r").unwrap()];
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a few hundred frames")]
    let n = (secs * 60.0).round() as usize;
    let mut frames = Vec::with_capacity(n);
    for _ in 0..n {
        app.update();
        let (body, t) = (app.world().get::<ActionBody>(player).unwrap(), app.world().get::<Transform>(player).unwrap());
        let drawn = CharacterFrame::new(body.frame_origin.offset(t.translation), Mover::yaw_of(t.rotation));
        let mut a = app.world_mut().get_mut::<Animator>(animator).unwrap();
        a.update(1.0 / 60.0, AnimTier::A0);
        a.drive.moved = sf_anim::RootDelta::ZERO;
        let world = |p: Vec3| WorldPos::ORIGIN.delta_f32(drawn.to_world(p));
        let samples = a.drive.ground.iter().map(|s| s.map(|s| (world(s.point), drawn.rotation() * s.normal))).collect();
        let foot_above = foot_joints.map(|j| {
            let p = world(a.output.model.translation(j));
            p.y - ramp_20_height(p)
        });
        let finite = a.output.model.mats.iter().all(bevy_math::Affine3A::is_finite);
        frames.push(ProbeFrame {
            root: world(Vec3::ZERO),
            samples,
            weight: a.output.feet.weight_max,
            grade: a.output.grade,
            foot_above,
            finite,
        });
    }
    frames
}

/// P-IK1 (ik-feel-diagnosis 2026-11-11, cause 1): the player's graph gets ground samples from
/// the level's statics under its legs, in the drawn frame. Exact on the data path: every sample
/// arrives and lies on the ramp's surface with its normal; foot placement turns on and the
/// grade goes positive uphill. Sanity on the pose: finite, feet not through the ramp.
/// `K` (`foot_probes` off) drops them all.
#[test]
fn the_player_probes_the_ground_under_its_feet() {
    let frames = probe_walk(Vec3::new(-12.0, 0.0, 2.5), ControllerSettings::default(), 3.0);
    // After the first frames, every leg is probed (short of the plateau's far edge, z = -9, where the
    // leading foot's probe misses the 2 m drop).
    let missing: Vec<(usize, Vec3, usize)> = frames
        .iter()
        .enumerate()
        .filter(|(_, f)| f.root.z > -8.0 && (f.samples.len() != 2 || f.samples.iter().any(Option::is_none)))
        .map(|(i, f)| (i, f.root, f.samples.iter().flatten().count()))
        .collect();
    assert!(missing.iter().all(|m| m.0 < 2), "every leg sampled after the first frames: missing at {missing:?}");
    let ramp: Vec<&ProbeFrame> = frames.iter().filter(|f| f.root.y > 0.3 && f.root.y < 1.7).collect();
    assert!(ramp.len() > 30, "walked up the 20° ramp: {} frames on it", ramp.len());
    let (tilt, cos20) = (20f32.to_radians().sin(), 20f32.to_radians().cos());
    for f in &ramp {
        for (p, n) in f.samples.iter().flatten() {
            if p.z < 0.3 && p.z > -4.8 {
                assert!((p.y - ramp_20_height(*p)).abs() < 1e-3, "sample on the ramp: {p}");
                assert!((n.y - cos20).abs() < 1e-3 && (n.z - tilt).abs() < 1e-3, "ramp normal (faces +z, down the slope): {n}");
            }
        }
    }
    let weight = ramp.iter().map(|f| f.weight).fold(0.0f32, f32::max);
    #[allow(clippy::cast_precision_loss, reason = "a few hundred frames")]
    let grade = ramp.iter().map(|f| f.grade).sum::<f32>() / ramp.len() as f32;
    let sink = ramp.iter().flat_map(|f| f.foot_above).fold(f32::INFINITY, f32::min);
    println!("20° ramp: {} frames, foot placement weight max {weight:.2}, mean grade {grade:.2}, lowest foot joint {sink:+.3} m", ramp.len());
    assert!(weight > 0.0, "foot placement on: {weight}");
    assert!(grade > 0.0, "uphill grade: {grade}");
    assert!(frames.iter().all(|f| f.finite), "a finite pose");
    assert!(sink > -0.05, "no foot joint through the ramp: {sink}");

    let off = probe_walk(Vec3::new(-12.0, 0.0, 2.5), ControllerSettings { foot_probes: false, ..ControllerSettings::default() }, 1.0);
    assert!(off.iter().all(|f| f.samples.iter().all(Option::is_none)), "K off: no samples");
    assert!(off.iter().all(|f| f.weight.abs() < f32::EPSILON), "K off: foot placement holds the animated pose");
}

/// Player death, "Revive", and BG-342: a load's arrival on the player's body (the traveler camera follows it) replaces
/// it with a fresh player body at its pose, under the same parent, and the camera and the mode follow the new one; a
/// door's arrival does not. A living body a physics layer held (knocked down) is replaced the same way: the fresh one
/// carries none of its holds.
#[test]
fn a_load_arriving_on_the_body_respawns_a_fresh_one() {
    let mut app = App::new();
    app.add_message::<TravelArrived>()
        .insert_resource(PlayerVisual { capsule: Handle::default(), nose: Handle::default(), material: Handle::default() })
        .insert_resource(sf_ui_bevy::UiKeymap(mw_controls_bevy::keymap()))
        .insert_resource(PlayerMode { on: true, paused: false, body: None, last_ground: None })
        .add_systems(Update, respawn_on_load);
    let root = app.world_mut().spawn_empty().id();
    let visual = PlayerVisual { capsule: Handle::default(), nose: Handle::default(), material: Handle::default() };
    let keymap = mw_controls_bevy::keymap();
    let dead = {
        let mut commands = app.world_mut().commands();
        spawn_body(&mut commands, &visual, &keymap, (WorldPos::ORIGIN, 0.5), root, false)
    };
    app.world_mut().flush();
    app.world_mut().entity_mut(dead).insert(sf_death_bevy::Dead);
    app.world_mut().resource_mut::<PlayerMode>().body = Some(dead);
    let camera = app.world_mut().spawn(PlayerCamera::new(dead)).id();
    let location = Location::new(mw_world::ids::exterior(), WorldPos::ORIGIN);
    // A door travel arriving on the corpse (the player died during its fade-out) is no load: no respawn.
    app.world_mut().write_message(TravelArrived { traveler: camera, to: location.clone(), rotation: Quat::IDENTITY, reload: false });
    app.update();
    assert_eq!(app.world().get::<PlayerCamera>(camera).unwrap().follow, dead, "a door arrival keeps the corpse");
    assert!(app.world().get::<sf_death_bevy::Dead>(dead).is_some());
    app.world_mut().write_message(TravelArrived { traveler: camera, to: location.clone(), rotation: Quat::IDENTITY, reload: true });
    app.update();
    let fresh = app.world().get::<PlayerCamera>(camera).unwrap().follow;
    assert_ne!(fresh, dead, "a new body");
    assert!(app.world().get_entity(dead).is_err(), "the dead body is gone");
    assert!(app.world().get::<PlayerBody>(fresh).is_some() && app.world().get::<sf_death_bevy::Dead>(fresh).is_none());
    assert!(app.world().get::<sf_death_bevy::DeathCycle>(fresh).is_some(), "armed for the next death");
    assert_eq!(app.world().get::<ChildOf>(fresh).unwrap().parent(), root);
    assert_eq!(app.world().resource::<PlayerMode>().body, Some(fresh));
    // A living body knocked down under a physics layer (held, waiting for a hand-back the load drops) goes too.
    let downed = takeover::Downed { taken: Some(fresh), terminal: false, until: 0 };
    app.world_mut().entity_mut(fresh).insert((downed, sf_action_bevy::PhysicsHeld));
    app.world_mut().write_message(TravelArrived { traveler: camera, to: location, rotation: Quat::IDENTITY, reload: true });
    app.update();
    let again = app.world().get::<PlayerCamera>(camera).unwrap().follow;
    assert_ne!(again, fresh, "a new body for the living one too");
    assert!(app.world().get_entity(fresh).is_err(), "the held body is gone");
    let e = app.world().entity(again);
    assert!(!e.contains::<takeover::Downed>() && !e.contains::<sf_action_bevy::PhysicsHeld>(), "no hold carried over");
    assert_eq!(app.world().resource::<PlayerMode>().body, Some(again));
}

/// parkour.md: a move with its own speed shows its slot's clip: a loop wraps, a roll fits its rule's time, and a wall run takes the clip
/// of its side. A slot without a clip in the graph shows none (the graph's own air states do).
#[test]
fn a_move_with_its_own_speed_shows_its_clip() {
    let rule = |id: &str, slots: &str, drive: &str| {
        let ron = format!(r#"[(id: "{id}", kind: Air, category: Landing, slots: [{slots}], drive: Some({drive}), exits: [(on: Spent, to: Loco)])]"#);
        let mut b = RuleSetBuilder::new();
        b.add_ron(&Origin::Framework, &sf_action::BASE_RULES).add_ron(&Origin::Framework, &ron);
        b.build().expect("the rules build").get(RuleKey::of(id)).expect("the rule").clone()
    };
    let animator = Animator::new(asset());
    let slots = AvatarSlots::default();
    let mut character = ActionCharacter::new(PLAYER_CHARACTER, ActionState::new(RuleKey::of("loco")), CharacterParams::default());
    let mut shown = |slot: &str, playhead: f32, rule: &sf_action::CompiledRule| {
        character.output.slot = Some(SlotKey::of(slot));
        character.output.playhead = playhead;
        avatar::driven_clip(rule, &character, &slots, &animator.asset, 0.0)
    };
    let clip = &animator.asset.clips[usize::from(animator.asset.graph.slot_clip("traverse.mantle.waist").expect("in the graph"))];
    let (len, loops) = (clip.duration, clip.loop_range.is_some());
    let own = rule("zorp", r#""traverse.mantle.waist""#, "Glide(time: Some(0.5))");
    let d = shown("traverse.mantle.waist", 0.25, &own).expect("its clip");
    let expect = if loops { 0.25 % len } else { len / 2.0 };
    assert!((d.playhead - expect).abs() < 1e-4 && d.clip == SlotKey::of("traverse.mantle.waist"), "{d:?}, clip {len} s, loops {loops}");
    assert_eq!(shown("air.jump", 0.1, &own), None, "no clip in the graph");
    let plain = rule("zorp", r#""traverse.mantle.waist""#, "Glide(time: Some(0.5))");
    let plain = sf_action::CompiledRule { rule: sf_action::MoveRule { drive: None, ..plain.rule.clone() }, ..plain };
    assert_eq!(shown("traverse.mantle.waist", 0.1, &plain), None, "no drive");
    let names = player_slots();
    for s in ["move.slide.start", "move.slide.loop", "air.land.roll", "wall.run.left", "wall.run.right"] {
        assert!(names.iter().any(|n| n == s), "{s} is loaded");
    }

    // Played in the full-body slot on that playhead, and handed back when the move ends.
    let mut animator = Animator::new(asset());
    let slot = animator.asset.graph.slot("full").expect("full slot");
    let mut feed = PlayerFeed::default();
    feed.driven = Some(avatar::DrivenClip { clip: SlotKey::of("traverse.mantle.waist"), playhead: 0.2 });
    character.output.slot = Some(SlotKey::of("traverse.mantle.waist"));
    for _ in 0..2 {
        avatar::traversal(&mut feed, &mut animator, &character, None, &slots, Some((0.0, 0.0)), 1.0, sf_action::Layer::Full);
        animator.update(1.0 / 60.0, AnimTier::A0);
    }
    assert!((animator.instance.montage(slot).expect("it plays").time - 0.2).abs() < 1e-3);
    feed.driven = None;
    avatar::traversal(&mut feed, &mut animator, &character, None, &slots, None, 1.0, sf_action::Layer::Full);
    animator.update(1.0 / 60.0, AnimTier::A0);
    assert!(animator.instance.montage(slot).is_none(), "back to locomotion");
}
