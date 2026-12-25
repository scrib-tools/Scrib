#![allow(clippy::float_cmp)] // exact by design: the fighter's vitals are its sheet's
//! C17a2 (combat-adapter.md "NPC fighters (C17a)"): a walker near the player's drawn sword becomes a fighter on its
//! own entity (its sheet's health, not hostile), is struck, reacts and dies through the walkers' `Kill` (a corpse that
//! keeps `ActionDriven`, no new mover); one left alone past `demote_s` sheds its action components so the walkers
//! rebuild it. Headless, no clips: synthetic slot lengths and the straight blade track of the sparring tests.

use std::sync::Arc;

use mw_game_core::player::{HOST_KEY, PlayerCharacter};
use mw_walkers_bevy::physics::{Dead, kills};
use mw_walkers_bevy::walkers::ActionDriven;
use sf_action_bevy::ActionTick;
use sf_character::OutfitKey;
use sf_character_bevy::{Character, CharacterBody, OutfitCacheKey, SmoothBodies};
use sf_combat_bevy::{CombatSystems, Combatant, CombatantDied, HitLanded};
use sf_controller_bevy::Mover;
use sf_records::RecordId;
use sf_stats_bevy::Stats;
use sf_stats_bevy::sf_stats::{ActorKey, StatOwner};

use super::*;
use crate::combat::PlayerCombat;
use crate::tests_combat_person::{players_sheet, set_values, sheet_of, stat_table};
use crate::npc_fighters::{NPC_FIGHTER_IDS, NpcFighter};
use crate::tests::{action, app_on, hold_key, mock};
use crate::vitals::CombatSheet;
use crate::vitals::testing::{HEALTH, add_stats, pool_of, sheet};

/// The walker's sheet: health, magicka, fatigue (three light hits of `DEFAULT_ATTACK` 10 kill it).
pub(crate) const NPC_POOLS: [f32; 3] = [25.0, 0.0, 100.0];

/// Hits and deaths, per fixed tick.
#[derive(Resource, Default)]
pub(crate) struct Log {
    pub(crate) hits: Vec<(u32, HitLanded)>,
    pub(crate) died: Vec<Entity>,
    /// (tick, mover, move) for every move start.
    pub(crate) starts: Vec<(u32, Entity, RuleKey)>,
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn record(
    tick: Res<ActionTick>,
    mut hits: MessageReader<HitLanded>,
    mut died: MessageReader<CombatantDied>,
    chars: Query<(Entity, &ActionCharacter)>,
    mut log: ResMut<Log>,
) {
    log.starts.extend(chars.iter().filter(|(_, c)| c.output.started).map(|(e, c)| (tick.0.0, e, c.state.mov)));
    log.hits.extend(hits.read().map(|h| (tick.0.0, *h)));
    log.died.extend(died.read().map(|d| d.who));
}

/// The armed player with stats, the game's rules and the slash track, plus the walkers' `kills`.
fn armed() -> (App, Entity) {
    armed_with(|_| {})
}

/// [`armed`], with `more` in the app.
pub(crate) fn armed_with(more: impl FnOnce(&mut App)) -> (App, Entity) {
    armed_on(&mw_base::GAME.text("levels/flat-slopes.ron"), more)
}

/// [`armed_with`] on the level `text`.
pub(crate) fn armed_on(text: &str, more: impl FnOnce(&mut App)) -> (App, Entity) {
    armed_as(text, [35.0, 50.0, 200.0], more)
}

/// [`armed_on`], the player with these pools (health, magicka, fatigue).
pub(crate) fn armed_as(text: &str, pools: [f32; 3], more: impl FnOnce(&mut App)) -> (App, Entity) {
    let sheet_def = sf_combat::load(&mw_combat::SWORD_1H, &tests_combat::slot_len).expect("sheet compiles");
    let (mut app, player) = app_on(&sf_level::Level::parse(text).expect("the level parses"), 60, &mw_controls_bevy::keymap(), |app| {
        add_stats(app);
        combat::add(app, Some(sheet_def.clone()), &PlayerClips::default());
        app.init_resource::<Log>()
            .add_systems(FixedUpdate, record.after(CombatSystems::Apply))
            .add_systems(Update, kills);
        more(app);
    });
    app.insert_resource(rules(&[], Some(&sheet_def)));
    tests_sparring::slash_tracks(&mut app);
    let stats = sheet(&app, StatOwner::Player(HOST_KEY), pools);
    app.world_mut().spawn((PlayerCharacter { key: HOST_KEY }, stats));
    app.world_mut().entity_mut(player).insert(PlayerBody);
    frames(&mut app, 30);
    (app, player)
}

pub(crate) fn frames(app: &mut App, n: usize) {
    for _ in 0..n {
        app.update();
    }
}

/// F, tapped: draws or sheathes (instant clips).
pub(crate) fn tap_f(app: &mut App) {
    hold_key(app, KeyCode::KeyF, true);
    frames(app, 2);
    hold_key(app, KeyCode::KeyF, false);
    frames(app, 2);
}

/// A wandering `NPC_` walker `dist` m ahead of the player (+Z), facing it: a dressed root with a mover and its sheet.
pub(crate) fn walker(app: &mut App, player: Entity, dist: f32) -> Entity {
    walker_at(app, player, Vec3::new(0.0, 0.0, dist), NPC_POOLS)
}

/// [`walker`] with its feet `off` the player's, and these pools.
pub(crate) fn walker_at(app: &mut App, player: Entity, off: Vec3, pools: [f32; 3]) -> Entity {
    let feet = app.world().get::<ActionBody>(player).unwrap().loco.position.offset(off);
    let cell = app.world_mut().spawn(Transform::IDENTITY).id();
    let body = app.world_mut().spawn(Transform::IDENTITY).id();
    let key = OutfitCacheKey { skeleton: "human".into(), outfit: OutfitKey(0), lod: 0, shape: 0, bodies: SmoothBodies::default(), roles: false };
    let character = CharacterBody { body, skeleton: "human".into(), key, outfit: Arc::default(), meshes: Vec::new(), cloth_joints: Vec::new() };
    let mover = Mover::new(feet, std::f32::consts::PI, feel::mover_params(), WorldPos::ORIGIN);
    let root = app
        .world_mut()
        .spawn((Character::record(mw_actors::NPC_KIND, RecordId::new("fargoth")), character, mover, Transform::IDENTITY, ChildOf(cell)))
        .id();
    let stats = sheet(app, StatOwner::Actor(ActorKey(u128::from(root.to_bits()))), pools);
    app.world_mut().entity_mut(root).insert(stats);
    root
}

/// A walk under the full-body montage slot and the test chair's seat loop.
fn seat_asset() -> Arc<sf_anim_bevy::AnimAsset> {
    struct OneClip(Clip);
    impl sf_anim_graph::CompileSource for OneClip {
        fn clip(&mut self, reference: &str) -> Result<(sf_bake::ProductKey, Clip), String> {
            Ok((sf_bake::ProductKey::new("anim.cook", reference), self.0.clone()))
        }
        fn subgraph(&mut self, _: &str) -> Result<sf_anim_graph::asset::GraphAsset, String> {
            Err("none".into())
        }
    }
    let skeleton = sf_anim::fixtures::biped();
    let src = sf_anim::fixtures::gait(&skeleton, "walk", 1.0, 1.4, 0.5, 0.6, &[("thigh_l", "foot_l", 0.0), ("thigh_r", "foot_r", 0.5)]);
    let clip = sf_anim::cook_clip(&skeleton, &src, &sf_anim::ClipRules::default(), &sf_anim::CookSettings::default()).unwrap();
    let ron = format!(
        r#"(nodes: {{"walk": Clip(clip: "walk"), "full_slot": Slot(slot: "{}", input: "walk")}}, layers: [(node: "full_slot")], slot_clips: ["seat.chair.b48.loop"])"#,
        mw_graphs::names::slots::FULL
    );
    let graph = sf_anim_graph::compile_str("npc", &ron, &skeleton, &mut OneClip(clip.clone())).unwrap();
    let clips = graph.clips.iter().map(|_| Arc::new(clip.clone())).collect();
    Arc::new(sf_anim_bevy::AnimAsset::new(Arc::new(skeleton), Arc::new(graph), clips).unwrap())
}

/// A walker on a chair (its `UseNear` served by the walkers' slot use) when the sword comes out: the fighter stands beside
/// the chair, which is free.
#[test]
#[allow(clippy::default_trait_access, reason = "empty verb and disabled lists: this crate has no smallvec dependency")]
fn a_sitter_near_a_drawn_sword_leaves_its_chair() {
    use mw_walkers_bevy::directive_drive::DirectiveDrive;
    use sf_people_bevy::slot_use::WalkerSlotUse;
    use sf_ai::slot_use::SlotPhase;
    use sf_ai::{DirectiveKind, DirectiveSource, DirectiveSpec, DirectiveStack, GameTime, SlotWant};
    use mw_walkers_bevy::walkers::ActorSpace;
    use sf_ai_bevy::{AiActor, AiDirectives};
    use sf_interaction_bevy::sf_interaction::{
        ClipFamily, Entrance, Frame, IkTargets, InteractableDef, Occupancy, Side, SlotDef, SlotKind, TagFilter, TagId, UserKey, VerbDef,
    };
    use sf_interaction_bevy::{IndexChange, InteractionClaims, InteractionPlugin};
    use sf_world::{Location, PlacementId, WorldspaceId};

    let (mut app, player) = armed_with(|app| {
        app.add_plugins(InteractionPlugin).init_resource::<AiDirectives>();
        mw_walkers_bevy::walkers::add_held(app);
        mw_walkers_bevy::walkers::add_slot_uses(app);
    });
    let npc = walker(&mut app, player, 1.2);
    let feet = app.world().get::<Mover>(npc).unwrap().loco.position;
    // The chair 0.6 m beside the walker, which stands at its entrance.
    let seat = feet.offset(Vec3::new(0.6, 0.0, 0.0));
    let slot = SlotDef {
        kind: SlotKind::Pose { family: TagId::of("seat") },
        local: Frame { translation: Vec3::ZERO, rotation: Quat::IDENTITY },
        band: 0.48,
        verb: VerbDef { verb: TagId::of("sit"), priority: 10, requires: TagFilter::default() },
        entrances: std::iter::once(Entrance { side: Side::Front, approach: Vec3::new(-0.6, 0.0, 0.0) }).collect(),
        clips: ClipFamily("seat.chair".to_owned()),
        ik: IkTargets::default(),
        reach: 0.0,
        occupancy: Occupancy::Pose,
        control: None,
        users: TagFilter::default(),
        group: None,
        queue: None,
    };
    let def = InteractableDef { id: RecordId::new("chair"), slots: vec![slot], verbs: Default::default(), material: None, destructible: None, carry: None, adverts: Vec::new() };
    let owner = app.world_mut().spawn_empty().id();
    let object = Frame { translation: seat.to_f64().as_vec3(), rotation: Quat::IDENTITY };
    app.world_mut().write_message(IndexChange::Insert { placement: PlacementId(1), def: Arc::new(def), object, owner, disabled: Default::default() });
    let (key, ws) = (ActorKey(7), WorldspaceId::new("test"));
    let mut stack = DirectiveStack::new(key, GameTime::default());
    let sit = DirectiveKind::UseNear { place: Location::new(ws.clone(), seat), radius: 5.0, want: SlotWant { all: vec!["seat".to_owned()] } };
    stack.push(DirectiveSpec::new(sit, DirectiveSource::Schedule), GameTime::default(), &mw_ai::MorrowindPolicy, &mut Vec::new());
    app.world_mut().resource_mut::<AiDirectives>().insert(stack);
    let body = app.world().get::<CharacterBody>(npc).unwrap().body;
    app.world_mut().entity_mut(body).insert(sf_anim_bevy::Animator::new(seat_asset()));
    app.world_mut().get_mut::<Mover>(npc).unwrap().animator = Some(body);
    app.world_mut().entity_mut(npc).insert((
        AiActor(key),
        ActorSpace(ws.clone()),
        DirectiveDrive::default(),
        sf_controller_bevy::MoveIntent::default(),
        sf_nav_bevy::NavCorridor::new(key, sf_nav::AgentClassId(0), ws, 1.4),
    ));
    let claimed = |app: &App| app.world().resource::<InteractionClaims>().0.hold(UserKey::Actor(key)).is_some();
    let sits = (0..600).any(|_| {
        app.update();
        app.world().get::<WalkerSlotUse>(npc).is_some_and(|u| matches!(u.phase(), SlotPhase::Using(_)))
    });
    assert!(sits && claimed(&app), "never sat");
    frames(&mut app, 60);
    let at = |p: WorldPos| seat.delta_f32(p).with_y(0.0).length();
    assert!(at(app.world().get::<Mover>(npc).unwrap().loco.position) < 0.05, "on the chair");

    tap_f(&mut app);
    frames(&mut app, 5);
    let w = app.world();
    assert!(w.get::<NpcFighter>(npc).is_some(), "promoted");
    assert!(w.get::<WalkerSlotUse>(npc).is_none() && !claimed(&app), "its chair is free");
    let off = at(w.get::<ActionBody>(npc).unwrap().loco.position);
    assert!((off - 0.6).abs() < 0.2, "the fighter stands at the chair's entrance: {off} m from the seat");
}

/// An idle and a turn round to the left (a root yaw of 180 degrees in 1.5 s), played by the `turn_clip` parameter.
fn turn_asset() -> Arc<sf_anim_bevy::AnimAsset> {
    struct Clips([Clip; 2]);
    impl sf_anim_graph::CompileSource for Clips {
        fn clip(&mut self, reference: &str) -> Result<(sf_bake::ProductKey, Clip), String> {
            let clip = self.0.iter().find(|c| c.name == reference).ok_or("no such clip")?;
            Ok((sf_bake::ProductKey::new("anim.cook", reference), clip.clone()))
        }
        fn subgraph(&mut self, _: &str) -> Result<sf_anim_graph::asset::GraphAsset, String> {
            Err("none".into())
        }
    }
    let skeleton = sf_anim::fixtures::biped();
    let clips = [("idle", 0.0), ("turn", std::f32::consts::PI)].map(|(name, yaw)| {
        let turned = sf_anim::fixtures::sampled(1.5, move |t| Quat::from_rotation_y(yaw * t / 1.5));
        let track = sf_anim::SourceTrack { joint: "root".into(), rotation: Some(turned), ..sf_anim::SourceTrack::default() };
        let src = sf_anim::SourceClip { name: name.into(), duration: 1.5, tracks: vec![track], ..sf_anim::SourceClip::default() };
        sf_anim::cook_clip(&skeleton, &src, &sf_anim::ClipRules::default(), &sf_anim::CookSettings::default()).unwrap()
    });
    let ron = r#"(
        params: [(name: "turn_clip", kind: Float(0.0))],
        nodes: {
            "sm": StateMachine(
                states: [(name: "idle", node: "idle"), (name: "turn", node: "turn")],
                transitions: [
                    (from: "idle", to: "turn", when: [Greater("turn_clip", 0.5)], blend: Inertialize(0.15)),
                    (from: "turn", to: "idle", when: [Less("turn_clip", 0.5)], blend: Inertialize(0.15)),
                ],
            ),
            "idle": Clip(clip: "idle", looping: true),
            "turn": Clip(clip: "turn", looping: false),
        },
        layers: [(node: "sm")],
    )"#;
    let graph = sf_anim_graph::compile_str("npc", ron, &skeleton, &mut Clips(clips.clone())).unwrap();
    let bound = graph.clips.iter().map(|c| Arc::new(clips.iter().find(|k| k.name == c.reference).unwrap().clone())).collect();
    Arc::new(sf_anim_bevy::AnimAsset::new(Arc::new(skeleton), Arc::new(graph), bound).unwrap())
}

/// A sword drawn near a walker in the middle of a turn clip: the fighter's body is drawn on from where it was and settles on its
/// facing, and the graph is back in its idle (the fighter's feed never writes the turn's parameter).
#[test]
fn a_walker_promoted_in_the_middle_of_a_turn_ends_it_without_a_jump() {
    use sf_controller::wrap_angle;
    use sf_controller_bevy::{ControllerSettings, LocomotionIntent, MoveIntent, SfControllerPlugin, TurnClipNames};

    let (mut app, player) = armed_with(|app| {
        app.add_plugins((sf_anim_bevy::SfAnimPlugin, SfControllerPlugin::<tests::Statics>::default()));
    });
    app.world_mut().resource_mut::<ControllerSettings>().params.turn_clips = Some(TurnClipNames {
        param: "turn_clip".into(),
        machine: "sm".into(),
        states: vec![("turn".into(), 1.0)],
        from: vec!["idle".into()],
        only_while: None,
    });
    let npc = walker(&mut app, player, 1.2);
    let body = app.world().get::<CharacterBody>(npc).unwrap().body;
    app.world_mut().entity_mut(body).insert((sf_anim_bevy::Animator::new(turn_asset()), sf_anim_bevy::AnimLod::forced(sf_anim_bevy::AnimTier::A0)));
    app.world_mut().get_mut::<Mover>(npc).unwrap().animator = Some(body);
    app.world_mut().entity_mut(npc).insert(MoveIntent::default());
    frames(&mut app, 10);
    let goal = wrap_angle(std::f32::consts::PI + 2.9);
    app.world_mut().get_mut::<MoveIntent>(npc).unwrap().0 = LocomotionIntent { desired_facing: Some(goal), ..LocomotionIntent::IDLE };
    frames(&mut app, 30);
    let m = app.world().get::<Mover>(npc).unwrap();
    assert!(m.body_turn().clip().is_some() && m.body_turn().offset().abs() > 1.0, "mid-turn: {:?}", m.body_turn());

    let graph = app.world().get::<sf_anim_bevy::Animator>(body).unwrap().asset.graph.clone();
    let (param, machine) = (graph.param("turn_clip").unwrap(), graph.node("sm").unwrap());
    let drawn = |app: &App| Mover::yaw_of(app.world().get::<Transform>(npc).unwrap().rotation);
    let (mut was, mut most, mut promoted) = (drawn(&app), 0.0f32, None);
    hold_key(&mut app, KeyCode::KeyF, true);
    for f in 0..240 {
        if f == 2 {
            hold_key(&mut app, KeyCode::KeyF, false);
        }
        app.update();
        let yaw = drawn(&app);
        most = most.max(wrap_angle(yaw - was).abs());
        was = yaw;
        if promoted.is_none() && app.world().get::<NpcFighter>(npc).is_some() {
            promoted = Some(wrap_angle(yaw - app.world().get::<ActionBody>(npc).unwrap().loco.motion.yaw));
        }
    }
    let behind = promoted.expect("promoted");
    println!("measurement: promoted {:.0} degrees behind, at most {:.1} degrees a frame", behind.to_degrees(), most.to_degrees());
    assert!(behind.abs() > 0.9, "in the middle of the turn: {behind}");
    assert!(most < 0.12, "the drawn body jumped {most} rad in a frame");
    let a = app.world().get::<sf_anim_bevy::Animator>(body).unwrap();
    assert_eq!(a.instance.params.get(param)[0], 0.0, "the turn's parameter is back");
    assert_eq!(graph.state_names(machine)[a.instance.current_state(machine).unwrap()], "idle");
    let end = wrap_angle(was - app.world().get::<ActionBody>(npc).unwrap().loco.motion.yaw);
    assert!(end.abs() < 0.02, "settled on its facing: {end} off");
}

fn health(app: &App, e: Entity) -> f32 {
    app.world().get::<Combatant>(e).unwrap().fighter.vitals.health.cur
}

/// Light presses (one every second) until `n` hits landed on `target` (at most `max_s` s): the landed hits.
pub(crate) fn strike(app: &mut App, target: Entity, n: usize, max_s: usize) -> Vec<(u32, HitLanded)> {
    let attack = action(app, PlayerAction::Button(ActionClass::Light));
    let on = |app: &App| app.world().resource::<Log>().hits.iter().filter(|(_, h)| h.defender == target).count();
    for _ in 0..max_s {
        mock(app, attack, true);
        frames(app, 2);
        app.world_mut().entity_mut(attack).insert(ActionMock::new(TriggerState::None, false, MockSpan::Manual));
        frames(app, 58);
        if on(app) >= n {
            break;
        }
    }
    app.world().resource::<Log>().hits.iter().filter(|(_, h)| h.defender == target).copied().collect()
}

#[test]
fn a_walker_near_a_drawn_sword_becomes_a_fighter_reacts_and_dies() {
    let (mut app, player) = armed();
    let npc = walker(&mut app, player, 1.2);
    frames(&mut app, 10);
    assert!(app.world().get::<NpcFighter>(npc).is_none(), "sheathed: still a walker");
    assert!(app.world().get::<Mover>(npc).is_some());
    tap_f(&mut app);
    frames(&mut app, 5);
    // Promoted in place: the same entity, its own sheet's health, not hostile, an id above the dummies'.
    let w = app.world();
    assert!(w.get::<NpcFighter>(npc).is_some() && w.get::<ActionDriven>(npc).is_some(), "promoted");
    assert!(w.get::<Mover>(npc).is_none() && w.get::<ActionBody>(npc).is_some(), "the mover became an action body");
    let fighter = &w.get::<Combatant>(npc).unwrap().fighter;
    assert_eq!((fighter.vitals.health.cur, fighter.vitals.health.max), (25.0, 25.0), "its sheet's health");
    assert!(!fighter.hostile);
    assert!(fighter.id.0 >= NPC_FIGHTER_IDS, "{:?}", fighter.id);
    assert_eq!(w.get::<CombatSheet>(npc).map(|l| l.owner), w.get::<Stats>(npc).map(|s| s.owner), "linked to its own sheet");

    // Struck: the sheet's health drops by the rules' amount and a reaction plays.
    let hits = strike(&mut app, npc, 1, 6);
    let (t, hit) = *hits.first().expect("a light hit on the fighter");
    assert_eq!((hit.attacker, hit.defender), (player, npc));
    assert_eq!(pool_of(&app, npc, HEALTH).0, 25.0 - mw_combat::DEFAULT_ATTACK);
    assert_eq!(health(&app, npc), 25.0 - mw_combat::DEFAULT_ATTACK, "combat reads it back");
    let sheet = app.world().resource::<PlayerCombat>().sheet.clone().unwrap();
    let reaction = sheet.reactions.lookup(hit.tier, hit.side).expect("a reaction");
    let starts = &app.world().resource::<Log>().starts;
    assert!(starts.contains(&(t + 1, npc, reaction)), "the reaction on the next tick: {starts:?}");

    // Dies on the third hit: `CombatantDied` names it, the walkers kill it, a corpse keeps `ActionDriven`.
    let hits = strike(&mut app, npc, 3, 10);
    assert_eq!(hits.len(), 3, "{hits:?}");
    frames(&mut app, 5);
    assert_eq!(app.world().resource::<Log>().died, [npc]);
    let w = app.world();
    assert!(w.get::<Dead>(npc).is_some(), "the walkers' Kill landed");
    assert!(w.get::<ActionDriven>(npc).is_some(), "the corpse keeps ActionDriven");
    assert!(w.get::<Mover>(npc).is_none(), "no walker rebuilt");
    assert!(w.get::<ActionBody>(npc).is_none() && w.get::<Combatant>(npc).is_none() && w.get::<NpcFighter>(npc).is_none());
}

/// BG-168: a physics layer that takes the fighter's death (Delirium: the dying window, the fall, the frozen corpse) is
/// asked once, `placed`, for a `Death`; the corpse is marked `Dead` and stripped as before, but no walkers' `Kill` follows
/// (it would ask the layer a second time and lay the limp ragdoll over the layer's fall).
#[test]
fn a_fighter_death_taken_by_the_layer_leaves_no_limp_ragdoll() {
    use mw_walkers_bevy::physics::{PhysicsTakeover, RagdollTakeover, TakeoverKind};
    use std::sync::Mutex;
    type Asks = Arc<Mutex<Vec<(Entity, TakeoverKind, bool)>>>;
    let (mut app, player) = armed();
    let asked: Asks = Arc::default();
    let log = asked.clone();
    app.insert_resource(RagdollTakeover(Arc::new(move |t: &PhysicsTakeover, _: &mut Commands| {
        log.lock().unwrap().push((t.root, t.kind, t.placed));
        true
    })));
    let npc = walker(&mut app, player, 1.2);
    tap_f(&mut app);
    frames(&mut app, 5);
    assert!(app.world().get::<NpcFighter>(npc).is_some(), "promoted");
    let hits = strike(&mut app, npc, 3, 10);
    assert_eq!(hits.len(), 3, "{hits:?}");
    frames(&mut app, 5);
    assert_eq!(app.world().resource::<Log>().died, [npc]);
    let asks: Vec<_> = asked.lock().unwrap().iter().filter(|a| a.0 == npc).copied().collect();
    assert_eq!(asks, [(npc, TakeoverKind::Death, true)], "asked once, placed, for the death: no Kill after it");
    let w = app.world();
    assert!(w.get::<Dead>(npc).is_some(), "marked dead");
    assert!(w.get::<ActionDriven>(npc).is_some() && w.get::<Mover>(npc).is_none(), "a corpse, no walker rebuilt");
    assert!(w.get::<ActionBody>(npc).is_none() && w.get::<Combatant>(npc).is_none() && w.get::<NpcFighter>(npc).is_none());
}

/// BG-436: a person who fights can be locked on by the player's press, at the chest of a body of its size; the setting
/// reaches the lock-on.
#[test]
fn the_player_locks_on_to_a_fighter() {
    use sf_console_bevy::sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
    let (mut app, player) = armed_with(|app| {
        app.add_plugins(TunablesPlugin);
        combat::register_tunables(app);
    });
    app.world_mut().write_message(SetTunable::new("combat.lock.view_back", "2.5", SetBy::Console));
    app.world_mut().write_message(SetTunable::new("combat.step.reach_inset_m", "0.4", SetBy::Console));
    app.world_mut().write_message(SetTunable::new("combat.soft_aim.cone_deg", "45", SetBy::Console));
    let npc = walker(&mut app, player, 4.0);
    let press = |app: &mut App| {
        app.world_mut().get_mut::<sf_action_bevy::PlayerInput>(player).unwrap().sampler.request_lock(sf_action::LockRequest::Toggle);
        frames(app, 3);
        app.world().get::<ActionCharacter>(player).unwrap().state.lock
    };
    assert_eq!(press(&mut app), None, "a walker with every weapon away is nobody's target");
    tap_f(&mut app);
    frames(&mut app, 5);
    let (id, height) = {
        let w = app.world();
        (w.get::<ActionCharacter>(npc).expect("promoted").id, w.get::<ActionBody>(npc).unwrap().params.height)
    };
    assert_eq!(press(&mut app), Some(sf_action::TargetId(id.0)));
    let aim = app.world().get::<sf_camera_bevy::Lockable>(npc).unwrap().aim_height;
    assert!(aim > 0.6 * height && aim < 0.8 * height, "{aim} of {height}");
    assert!((app.world().resource::<sf_combat_bevy::LockConfig>().params.view_back - 2.5).abs() < 1e-6);
    assert!((app.world().resource::<sf_combat_bevy::LockConfig>().step_inset - 0.4).abs() < 1e-6);
    assert!((app.world().resource::<sf_combat_bevy::LockConfig>().soft.cone - 45f32.to_radians()).abs() < 1e-6);
}

#[test]
fn a_fighter_left_alone_past_demote_s_is_a_walker_again() {
    let (mut app, player) = armed();
    let npc = walker(&mut app, player, 4.0);
    tap_f(&mut app);
    frames(&mut app, 5);
    assert!(app.world().get::<NpcFighter>(npc).is_some(), "promoted at 4 m");
    tap_f(&mut app);
    // Sheathed: 5 s (`mw.combat.npc.demote_s`) alone, then it sheds the action components.
    frames(&mut app, 60 * 4);
    assert!(app.world().get::<NpcFighter>(npc).is_some(), "still a fighter after 4 s");
    frames(&mut app, 60 * 2);
    let w = app.world();
    assert!(w.get::<NpcFighter>(npc).is_none() && w.get::<ActionBody>(npc).is_none() && w.get::<Combatant>(npc).is_none(), "demoted");
    // What `walkers::attach` rebuilds a walker from: a dressed record without a mover nor `ActionDriven`.
    assert!(w.get::<ActionDriven>(npc).is_none() && w.get::<Mover>(npc).is_none() && w.get::<Character>(npc).is_some());
    assert!(w.get::<Dead>(npc).is_none());
}

/// CB-17a's knockdown: the sparring level's armed knockdown blow (I) primes NPC fighters too: the player's next light
/// hit on the townsperson lands as a knockdown through its outfit's poise, the down move starts on the next tick,
/// the blow disarms, and once the down clip has played it gets up a living fighter.
#[test]
fn the_armed_knockdown_blow_knocks_an_npc_fighter_down_and_it_gets_up() {
    use crate::dummy::{KnockdownBlow, KnockdownPrimed};
    use crate::takeover::Downed;
    let (mut app, player) = armed();
    dummy::systems::<tests::Statics>(&mut app);
    let npc = walker(&mut app, player, 1.2);
    tap_f(&mut app);
    frames(&mut app, 5);
    assert!(app.world().get::<NpcFighter>(npc).is_some(), "promoted");
    app.world_mut().resource_mut::<KnockdownBlow>().armed = true;
    let hits = strike(&mut app, npc, 1, 6);
    let (t, hit) = *hits.first().expect("a hit on the fighter");
    assert_eq!((hit.defender, hit.tier), (npc, sf_combat::Tier::Knockdown));
    let sheet = app.world().resource::<PlayerCombat>().sheet.clone().unwrap();
    let down = sheet.reactions.lookup(sf_combat::Tier::Knockdown, hit.side).expect("a knockdown entry");
    assert!(app.world().resource::<Log>().starts.contains(&(t + 1, npc, down)), "down on the next tick");
    assert_eq!(*app.world().resource::<KnockdownBlow>(), KnockdownBlow { armed: false, landed: 1 });
    // The down clip (the harness's 0.5 s) has played and the get-up with it: standing, alive, still a fighter.
    frames(&mut app, 120);
    let w = app.world();
    assert!(w.get::<Downed>(npc).is_none(), "got up");
    assert!(w.get::<KnockdownPrimed>(npc).is_none(), "unprimed");
    assert!(w.get::<NpcFighter>(npc).is_some() && !w.get::<Combatant>(npc).unwrap().fighter.dead());
    assert!(w.resource::<Log>().died.is_empty());
}

/// `AI15c` (ai-combat.md "The C6 seam"): a promoted NPC engaged with nobody is moved by its `NpcSteer` alone (the AI's
/// search, flight or rally steer a fighter, walker systems skip it), and stays not hostile.
#[test]
fn a_steer_moves_a_promoted_npc_engaged_with_nobody() {
    use sf_combat_bevy::npc::{NpcEngage, NpcSteer};
    let (mut app, player) = armed();
    let npc = walker(&mut app, player, 1.2);
    tap_f(&mut app);
    frames(&mut app, 5);
    assert!(app.world().get::<NpcFighter>(npc).is_some(), "promoted by the drawn sword");
    let from = app.world().get::<ActionBody>(npc).unwrap().loco.position;
    let to = from.offset(Vec3::new(3.0, 0.0, 0.0));
    app.world_mut().entity_mut(npc).insert((NpcEngage { target: None }, NpcSteer { to, gait: 1.0 }));
    frames(&mut app, 60);
    let moved = from.delta_f32(app.world().get::<ActionBody>(npc).unwrap().loco.position);
    assert!(moved.x > 0.5 && moved.z.abs() < 0.3 * moved.x, "toward the steer point: {moved:?}");
    assert!(!app.world().get::<Combatant>(npc).unwrap().fighter.hostile, "engaged with nobody: not hostile");
}

/// `AI15c` end to end on the game's own perception (`mw_walkers_bevy::sight`, the hit bridge, the concern plugin): the
/// player draws, a walker beside it is promoted (C17a), the player strikes it once. Its temperament answers the hit
/// through the shipped `attacked.owner.any` row (Confront: fight back), the combat drive engages, the glue names the
/// player in its `NpcEngage`, and C6 swings light1 at the player within 4 s of the hit.
#[test]
fn a_struck_npc_that_fights_back_engages_and_swings_at_the_player() {
    use sf_combat_bevy::npc::NpcEngage;
    let (mut app, player) = armed_with(mw_walkers_bevy::sight::add::<tests::Statics>);
    tests_sparring::light1_only(&mut app, 1.0);
    let npc = walker(&mut app, player, 1.2);
    app.world_mut().entity_mut(npc).insert((sf_ai_bevy::AiActor(ActorKey(7)), mw_walkers_bevy::sight::observer(1.8)));
    tap_f(&mut app);
    frames(&mut app, 5);
    assert!(app.world().get::<NpcFighter>(npc).is_some(), "promoted by the drawn sword");
    assert!(app.world().get::<NpcEngage>(npc).is_none(), "not hit yet: nobody to fight");
    let hits = strike(&mut app, npc, 1, 6);
    let (t0, _) = *hits.first().expect("the player's hit");
    frames(&mut app, 240);
    let me = app.world().get::<ActionCharacter>(player).unwrap().id;
    assert_eq!(app.world().get::<NpcEngage>(npc).map(|e| e.target), Some(Some(me)), "engaged with the player");
    assert!(app.world().get::<Combatant>(npc).unwrap().fighter.hostile, "engaged: hostile");
    let light1 = app.world().resource::<PlayerCombat>().sheet.as_ref().unwrap().rule_key("light1");
    let swings: Vec<u32> = app.world().resource::<Log>().starts.iter().filter(|(t, e, m)| *e == npc && *m == light1 && *t > t0).map(|s| s.0).collect();
    assert!(swings.first().is_some_and(|&t| t <= t0 + 240), "the NPC swings within 4 s of the hit (tick {t0}): {swings:?}");
}

/// Everyone is timid (a made-up townsfolk).
struct Timid(sf_ai::TemperamentId);

impl sf_ai::RelationOf for Timid {
    fn relation(&self, _: ActorKey, _: &sf_ai::Concern) -> sf_ai::ConcernRelation {
        sf_ai::ConcernRelation::Stranger
    }

    fn temperament(&self, _: ActorKey) -> Option<sf_ai::TemperamentId> {
        Some(self.0)
    }
}

/// A timid townsperson in a yard with a wall behind it, a fighter by the player's drawn sword, just struck by it. Its home.
fn struck_and_timid() -> (App, Entity, Entity, WorldPos) {
    use sf_ai_bevy::AiFlightConfig;
    use sf_nav::{AgentClassId, AreaId, GridBackend, GridCell, GridConfig, PolyFlags};
    use sf_world::WorldspaceId;
    let ws = WorldspaceId::new("yard");
    let class = AgentClassId(0);
    // Floor from x 0 and z 0, but for a wall 4 m behind the townsperson (the player stands at x 0, z 10 and strikes south).
    let row = ".".repeat(32);
    let behind = format!("{}{}", "#".repeat(6), ".".repeat(26));
    let rows: Vec<&str> = (0..32).map(|z| if z == 15 { &*behind } else { &*row }).collect();
    let mut grid = GridBackend::new(GridConfig { cell_size: 1.0, tile_cells: 32 }).unwrap();
    grid.insert_rows(&ws, class, 0.5, &rows, |c| (c == '.').then_some(GridCell::new(0.0, AreaId(1), PolyFlags::WALK))).unwrap();
    let (mut app, player) = armed_with(|app| {
        mw_walkers_bevy::sight::add::<tests::Statics>(app);
        app.add_plugins((sf_nav_bevy::NavPlugin, sf_nav_bevy::NavQueryPlugin)).insert_resource(sf_nav_bevy::NavMeshes(Box::new(grid)));
    });
    let timid = app.world().resource::<sf_ai_bevy::AiConcernRules>().0.temperaments().id("flee").expect("a shipped temperament");
    app.insert_resource(sf_ai_bevy::AiRelations(Box::new(Timid(timid))));
    {
        // The test level is small.
        let mut cfg = app.world_mut().resource_mut::<AiFlightConfig>();
        (cfg.enabled, cfg.flee_m, cfg.rally_m) = (true, 14.0, 10.0);
    }
    let npc = walker(&mut app, player, 1.2);
    let nav = sf_nav_bevy::NavCorridor::new(ActorKey(7), class, ws, 1.4);
    app.world_mut().entity_mut(npc).insert((sf_ai_bevy::AiActor(ActorKey(7)), mw_walkers_bevy::sight::observer(1.8), nav));
    tap_f(&mut app);
    frames(&mut app, 5);
    assert!(app.world().get::<NpcFighter>(npc).is_some(), "promoted by the drawn sword");
    let home = app.world().get::<ActionBody>(npc).unwrap().loco.position;
    assert!(!strike(&mut app, npc, 1, 6).is_empty(), "the player's hit");
    (app, player, npc, home)
}

/// `AI37` from the blow on: the player strikes a timid townsperson with a drawn sword, so it is a fighter by then. It
/// cries no fight: it runs round a wall of the navmesh, stands far off looking back, and there it is a walker again that
/// still knows its way home (`mw_walkers_bevy` `a_fighter_that_becomes_a_walker_on_the_run_still_goes_home`).
#[test]
fn a_timid_person_struck_with_a_drawn_sword_runs_round_a_wall_and_becomes_a_walker_again() {
    use sf_ai_bevy::{AiCombat, AiFlight};
    use sf_combat_bevy::npc::{NpcEngage, NpcLook, NpcSteer};
    let (mut app, player, npc, home) = struck_and_timid();
    let wall = |x: i32, z: i32| (-8..6).contains(&x) && z == 15;
    let (mut steered, mut looked) = (false, false);
    for _ in 0..60 * 12 {
        frames(&mut app, 1);
        let w = app.world();
        assert!(w.get::<AiCombat>(npc).is_none(), "never a fight");
        let Some(body) = w.get::<ActionBody>(npc) else { break };
        assert!(!w.get::<Combatant>(npc).unwrap().fighter.hostile);
        assert!(w.get::<NpcEngage>(npc).is_none_or(|e| e.target.is_none()));
        let p = body.loco.position.to_f64();
        #[allow(clippy::cast_possible_truncation)] // a small level
        let cell = (p.x.floor() as i32, p.z.floor() as i32);
        assert!(!wall(cell.0, cell.1), "through the wall at {p:?}");
        steered |= w.get::<NpcSteer>(npc).is_some();
        looked |= steered && w.get::<NpcLook>(npc).is_some();
    }
    let w = app.world();
    assert!(steered && looked, "it ran, then stood looking back: {steered} {looked}");
    let flight = w.get::<AiFlight>(npc).expect("a flight");
    let at = w.get::<ActionBody>(player).unwrap().loco.position;
    println!("home {home:?}, struck by {at:?}: {flight:?}");
    assert!(home.delta_f32(flight.home.0).length() < 1.5, "home is where it was struck");
    // Far from the sword it is a walker again (`walkers::attach` rebuilds its body from this).
    assert!(w.get::<NpcFighter>(npc).is_none() && w.get::<ActionBody>(npc).is_none() && w.get::<ActionDriven>(npc).is_none(), "demoted");
}

/// Killed on the run as a fighter: the corpse keeps nothing of its flight.
#[test]
fn a_fighter_killed_on_the_run_keeps_nothing_of_its_flight() {
    use sf_ai_bevy::{AiEngaged, AiFlight, AiPin};
    use sf_combat_bevy::npc::{NpcEngage, NpcLook, NpcSteer};
    let (mut app, _, npc, _) = struck_and_timid();
    assert!(app.world().get::<AiFlight>(npc).is_some() && app.world().get::<NpcSteer>(npc).is_some(), "on the run");
    app.world_mut().get_mut::<Combatant>(npc).unwrap().fighter.vitals.health.cur = 0.0;
    app.world_mut().write_message(CombatantDied { who: npc, killer: None });
    frames(&mut app, 30);
    let w = app.world();
    assert!(w.get::<Dead>(npc).is_some() && w.get::<ActionBody>(npc).is_none(), "a corpse");
    let left = [w.get::<AiFlight>(npc).is_some(), w.get::<AiPin>(npc).is_some(), w.get::<AiEngaged>(npc).is_some(), w.get::<NpcEngage>(npc).is_some(), w.get::<NpcSteer>(npc).is_some(), w.get::<NpcLook>(npc).is_some()];
    assert_eq!(left, [false; 6], "flight, pin, engaged, engage, steer, look");
    assert_eq!(w.resource::<sf_nav_bevy::NavQueries>().published().count(), 0, "no path reply left");
}

/// Killed while it holds an attack token: the token is back before the body is [`Dead`], and the corpse keeps nothing that
/// would keep the fight's systems awake.
#[test]
fn a_fighter_killed_with_a_token_gives_it_back_and_leaves_no_fight_behind() {
    use sf_ai_bevy::{AiCombat, AiEngaged, AiFoe, AiPin};
    use sf_combat_bevy::npc::{NpcEngage, NpcSteer, TokenLedger};
    let (mut app, player) = armed_with(mw_walkers_bevy::sight::add::<tests::Statics>);
    tests_sparring::light1_only(&mut app, 1.0);
    let npc = walker(&mut app, player, 1.2);
    app.world_mut().entity_mut(npc).insert((sf_ai_bevy::AiActor(ActorKey(7)), mw_walkers_bevy::sight::observer(1.8)));
    tap_f(&mut app);
    frames(&mut app, 5);
    assert!(!strike(&mut app, npc, 1, 6).is_empty(), "the player's hit");
    let holders = |app: &App| app.world().resource::<TokenLedger>().book.pools.values().map(|p| p.holders.len()).sum::<usize>();
    assert!((0..240).any(|_| {
        frames(&mut app, 1);
        holders(&app) > 0
    }), "it asks for its attack");
    let w = app.world_mut();
    assert!(w.get::<AiEngaged>(npc).is_some() && w.get::<AiFoe>(npc).is_some() && w.get::<AiPin>(npc).is_some(), "in a fight");
    w.get_mut::<Combatant>(npc).unwrap().fighter.vitals.health.cur = 0.0;
    w.write_message(CombatantDied { who: npc, killer: None });
    assert!((0..30).any(|_| {
        frames(&mut app, 1);
        app.world().get::<Dead>(npc).is_some()
    }), "a corpse");
    assert_eq!(holders(&app), 0, "its token is back");
    frames(&mut app, 30);
    let w = app.world();
    let left = [w.get::<AiEngaged>(npc).is_some(), w.get::<AiFoe>(npc).is_some(), w.get::<AiPin>(npc).is_some(), w.get::<NpcEngage>(npc).is_some(), w.get::<NpcSteer>(npc).is_some()];
    assert_eq!(left, [false; 5], "engaged, foe, pin, engage, steer");
    assert!(w.get::<AiCombat>(npc).is_some() && w.get::<ActionBody>(npc).is_none(), "whom it fought stays, its body goes");
    let ledger = w.resource::<TokenLedger>();
    assert!(ledger.requests.is_empty() && ledger.releases.is_empty() && holders(&app) == 0, "{ledger:?}");
}

// --- Creature fighters (C6f) ---------------------------------------------------------------------

/// A creature rig on the biped fixture: one walk clip (1.4 m/s, 1 s) under the full-body slot, played as each of
/// `slot_clips` with an `attack.hit` key at 0.4 s (the rig's own `Hit` key; 0.56 m of travel to it, under the lunge).
pub(crate) fn creature_asset(slot_clips: &[&str]) -> Arc<sf_anim_bevy::AnimAsset> {
    struct OneClip(Clip);
    impl sf_anim_graph::CompileSource for OneClip {
        fn clip(&mut self, reference: &str) -> Result<(sf_bake::ProductKey, Clip), String> {
            Ok((sf_bake::ProductKey::new("anim.cook", reference), self.0.clone()))
        }
        fn subgraph(&mut self, _: &str) -> Result<sf_anim_graph::asset::GraphAsset, String> {
            Err("none".into())
        }
    }
    let skeleton = sf_anim::fixtures::biped();
    let src = sf_anim::fixtures::gait(&skeleton, "walk", 1.0, 1.4, 0.5, 0.6, &[("thigh_l", "foot_l", 0.0), ("thigh_r", "foot_r", 0.5)]);
    let mut clip = sf_anim::cook_clip(&skeleton, &src, &sf_anim::ClipRules::default(), &sf_anim::CookSettings::default()).unwrap();
    clip.events.push(sf_anim::Event::point(0.4, mw_anim::events::ATTACK_HIT));
    let names: Vec<String> = slot_clips.iter().map(|c| format!("{c:?}")).collect();
    let ron = format!(
        r#"(nodes: {{"walk": Clip(clip: "walk"), "full_slot": Slot(slot: "{}", input: "walk")}}, layers: [(node: "full_slot")], slot_clips: [{}])"#,
        mw_graphs::names::slots::FULL,
        names.join(", ")
    );
    let graph = sf_anim_graph::compile_str("creature", &ron, &skeleton, &mut OneClip(clip.clone())).unwrap();
    let clips = graph.clips.iter().map(|_| Arc::new(clip.clone())).collect();
    Arc::new(sf_anim_bevy::AnimAsset::new(Arc::new(skeleton), Arc::new(graph), clips).unwrap())
}

/// A wandering creature walker of `skeleton` `dist` m ahead of the player, facing it, its rig `asset` on its body.
pub(crate) fn creature(app: &mut App, player: Entity, dist: f32, skeleton: &str, asset: Arc<sf_anim_bevy::AnimAsset>) -> Entity {
    let root = walker(app, player, dist);
    let body = app.world().get::<CharacterBody>(root).unwrap().body;
    let mut character = app.world().get::<CharacterBody>(root).unwrap().clone();
    character.skeleton = skeleton.into();
    app.world_mut().entity_mut(root).insert((Character::record(mw_actors::CREATURE_KIND, RecordId::new(skeleton)), character));
    app.world_mut().entity_mut(body).insert(sf_anim_bevy::Animator::new(asset));
    root
}

/// Waits (a few seconds at most) until `skeleton`'s rig sheet is no longer building off the frame.
pub(crate) fn wait_rig(app: &mut App, skeleton: &str) {
    for _ in 0..2000 {
        frames(app, 1);
        if !app.world().resource::<creature_fighters::CreatureRigs>().building(skeleton) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    panic!("the {skeleton} rig is still building");
}

/// The rig sheet is never built inside the fixed tick: a creature near a drawn weapon whose skeleton's sheet is still
/// building off the frame stays a walker.
#[test]
fn a_creature_whose_rig_is_still_building_is_not_promoted() {
    let (mut app, player) = armed();
    let never = bevy_tasks::AsyncComputeTaskPool::get_or_init(bevy_tasks::TaskPool::default).spawn(std::future::pending());
    app.world_mut().resource_mut::<creature_fighters::CreatureRigs>().hold("tusker", never);
    let beast = creature(&mut app, player, 1.2, "tusker", creature_asset(&["Attack1", "Hit1"]));
    tap_f(&mut app);
    frames(&mut app, 30);
    let w = app.world();
    assert!(w.get::<NpcFighter>(beast).is_none() && w.get::<Mover>(beast).is_some(), "still a walker");
    assert!(w.resource::<creature_fighters::CreatureRigs>().ready("tusker").is_none());
}

/// C6f end to end: a creature walker struck by the player is promoted with its rig's own sheet (the framework's `loco`
/// idle, its sheet's stats), its temperament engages it, it presses one of its own `attackN` moves, the strike volume
/// (a zero-length segment on its strike joint) lands on the player, and lethal hits kill it like an NPC fighter.
#[test]
fn a_struck_creature_fights_back_with_its_own_attacks_and_dies() {
    use sf_combat_bevy::npc::NpcEngage;
    let (mut app, player) = armed_with(mw_walkers_bevy::sight::add::<tests::Statics>);
    let asset = creature_asset(&["Attack1", "Attack2", "Attack3", "Hit1"]);
    let crab = creature(&mut app, player, 1.2, "kagouti", asset);
    wait_rig(&mut app, "kagouti");
    app.world_mut().entity_mut(crab).insert((sf_ai_bevy::AiActor(ActorKey(7)), mw_walkers_bevy::sight::observer(1.8)));
    tap_f(&mut app);
    frames(&mut app, 5);
    let w = app.world();
    assert!(w.get::<NpcFighter>(crab).is_some() && w.get::<Mover>(crab).is_none(), "promoted by the drawn sword");
    let c = w.get::<ActionCharacter>(crab).unwrap();
    assert_eq!(c.state.mov, RuleKey::of("loco"), "idle in the framework's loco rule");
    let rig = c.state.mode.moveset.expect("a moveset");
    assert_ne!(Some(rig), w.resource::<PlayerCombat>().sheet.as_ref().map(|s| s.key), "its own sheet, not the player's");
    assert_eq!(health(&app, crab), NPC_POOLS[0], "its sheet's health");

    let hits = strike(&mut app, crab, 1, 6);
    let (t0, _) = *hits.first().expect("the player's hit");
    // Until its first bite lands (at most 5 s): the player keeps its health for the end.
    let bitten = |app: &App| app.world().resource::<Log>().hits.iter().any(|(_, h)| h.attacker == crab && h.defender == player);
    for _ in 0..300 {
        frames(&mut app, 1);
        if bitten(&app) {
            break;
        }
    }
    let me = app.world().get::<ActionCharacter>(player).unwrap().id;
    assert_eq!(app.world().get::<NpcEngage>(crab).map(|e| e.target), Some(Some(me)), "engaged with the player");
    let attacks = ["kagouti.attack1", "kagouti.attack2", "kagouti.attack3"].map(RuleKey::of);
    let log = app.world().resource::<Log>();
    let own: Vec<_> = log.starts.iter().filter(|(t, e, m)| *e == crab && *t > t0 && attacks.contains(m)).collect();
    assert!(!own.is_empty(), "the creature starts one of its own attacks: {:?}", log.starts.iter().filter(|s| s.1 == crab).collect::<Vec<_>>());
    let bitten: Vec<_> = log.hits.iter().filter(|(_, h)| h.attacker == crab && h.defender == player).collect();
    assert!(!bitten.is_empty(), "its strike lands on the player: attacks {own:?}");

    let hits = strike(&mut app, crab, 3, 12);
    assert!(hits.len() >= 3, "{hits:?}");
    frames(&mut app, 5);
    assert!(app.world().resource::<Log>().died.contains(&crab));
    assert!(app.world().get::<Dead>(crab).is_some(), "the walkers' Kill landed");
}

/// A creature whose rig has nothing to swing (no `Attack1`, the `Target` route) is promoted with a sheet of its
/// reactions only: struck, it reacts on its own `Hit1` and never starts an attack.
#[test]
fn a_creature_rig_with_no_attacks_is_a_target_that_reacts() {
    let (mut app, player) = armed();
    let raven = creature(&mut app, player, 1.2, "raven", creature_asset(&["Idle2", "Hit1"]));
    wait_rig(&mut app, "raven");
    tap_f(&mut app);
    frames(&mut app, 5);
    assert!(app.world().get::<NpcFighter>(raven).is_some(), "promoted as a target");
    let hits = strike(&mut app, raven, 1, 6);
    let (t, _) = *hits.first().expect("a light hit on the target");
    frames(&mut app, 120);
    let rules = &app.world().resource::<ActionRules>().rules;
    let own: Vec<_> = app.world().resource::<Log>().starts.iter().filter(|s| s.1 == raven).filter_map(|s| Some((s.0, rules.get(s.2)?.rule.id.clone()))).collect();
    assert!(own.contains(&(t + 1, "raven.react.small.front".to_owned())), "its own reaction on the next tick: {own:?}");
    assert!(own.iter().all(|(_, id)| !id.contains("attack")), "never attacks: {own:?}");
}

/// A rig whose sheet cannot be built (here a species tactics file that doesn't parse) is skipped, never a panic: the
/// creature stays a walker.
#[test]
fn a_creature_whose_rig_sheet_fails_stays_a_walker() {
    let (mut app, player) = armed();
    let mut files = PlayerFiles::from_base();
    files.creature_tactics.insert("kagouti".into(), "(rows: [".into());
    app.world_mut().resource_mut::<combat::SheetClips>().0.files = Arc::new(files);
    let crab = creature(&mut app, player, 1.2, "kagouti", creature_asset(&["Attack1", "Hit1"]));
    wait_rig(&mut app, "kagouti");
    tap_f(&mut app);
    frames(&mut app, 30);
    let w = app.world();
    assert!(w.get::<NpcFighter>(crab).is_none() && w.get::<Mover>(crab).is_some(), "still a walker");
}

/// The held weapon's record decides a hit only with `mw.combat.weapon_damage.enabled` on, live: a made-up blade of
/// 4-12 takes the flat 10 off, 12 on (its max: no roll), 10 again.
#[test]
fn a_weapons_own_numbers_reach_the_contact_only_with_the_switch_on() {
    use sf_console_bevy::sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
    let (mut app, player) = armed_with(|app| {
        app.add_plugins(TunablesPlugin);
        stat_table(app);
    });
    skilled(&mut app, 100.0);
    app.world_mut().write_message(SetTunable::new("mw.combat.rules", "modern", SetBy::Console));
    let blade = tests_weapon_class::hold(&mut app, player, "zorp_blade");
    assert!(app.world().get::<Character>(blade).is_some());
    let npc = walker(&mut app, player, 1.2);
    tap_f(&mut app);
    frames(&mut app, 5);
    assert!(app.world().resource::<combat::CombatTuning>().weapon_damage, "on by default");
    for (on, want) in [(false, 10.0), (true, 12.0), (false, 10.0)] {
        app.world_mut().get_mut::<Combatant>(npc).unwrap().fighter.vitals.health.cur = 25.0;
        // As the console sets it: through the store, not the tuning it is copied to.
        app.world_mut().write_message(SetTunable::new("mw.combat.weapon_damage.enabled", on.to_string(), SetBy::Console));
        frames(&mut app, 2);
        assert_eq!(app.world().resource::<combat::CombatTuning>().weapon_damage, on);
        let before = app.world().resource::<Log>().hits.len();
        let hits = strike(&mut app, npc, before + 1, 6);
        let hit = hits.last().expect("a hit").1;
        assert!((hit.damage.total() - want).abs() < 1e-4, "switch {on}: {} of {want}", hit.damage.total());
        frames(&mut app, 60);
    }
}

/// Two people the host gave nothing strike with their records' own weapons: a blade of 1-3 and one of 4-17 take their own
/// numbers off the player, bare hands the flat 10. They are skilled enough to always hit.
#[test]
fn two_people_strike_with_their_own_records_weapons() {
    use tes3::esp::{Weapon, WeaponType};
    let struck_by = |own: &[&str]| {
        let (mut app, player) = armed_with(|app| {
            stat_table(app);
            mw_walkers_bevy::sight::add::<tests::Statics>(app);
        });
        by_the_modern_rules(&mut app);
        let mut db = RecordDb::new();
        db.register::<Weapon>("WEAP").unwrap();
        let src = db.add_source("test", &[]);
        for (id, weapon_type, r) in [("zorp_small", WeaponType::LongBladeOneHand, (1, 3)), ("zorp_long", WeaponType::LongBladeOneHand, (4, 17))] {
            let data = tes3::esp::WeaponData { weapon_type, chop_min: r.0, chop_max: r.1, slash_min: r.0, slash_max: r.1, thrust_min: r.0, thrust_max: r.1, ..Default::default() };
            db.define(src, RecordId::new(id), Weapon { id: id.into(), data, ..Default::default() }).unwrap();
        }
        let rules = mw_actors::equip::EquipRules::from_db(&db);
        defense::systems(&mut app, defense::DefenseRecords::new(Arc::new(db), rules, 1.0));
        tests_sparring::light1_only(&mut app, 1.0);
        let npc = walker(&mut app, player, 1.2);
        app.world_mut().entity_mut(npc).insert((sf_ai_bevy::AiActor(ActorKey(7)), mw_walkers_bevy::sight::observer(1.8)));
        set_values(&mut app, npc, sheet_of(50.0, 0.0, 0.0, 100.0));
        tests_hit_fx::carries(&mut app, npc, own);
        tap_f(&mut app);
        frames(&mut app, 5);
        strike(&mut app, npc, 1, 6);
        next_hit(&mut app, npc, player, 0).damage.total()
    };
    for (own, want) in [(&["zorp_small"][..], 3.0), (&["zorp_long"], 17.0), (&[], 10.0)] {
        let got = struck_by(own);
        assert!((got - want).abs() < 1e-3, "{own:?}: {got} of {want}");
    }
}

/// The Strength and the skill of that weapon on the person's own sheet count: Strength 80 is x 1.3 (`fDamageStrengthBase` 0.5,
/// `fDamageStrengthMult` 0.1), the skill of 60 aims it; the long blade's skill does nothing for a dagger.
#[test]
fn a_persons_own_strength_and_skill_count_for_its_own_weapon() {
    use sf_stats_bevy::sf_stats::{ApplyCtx, Cause, CauseKind, Inputs, Settle, Sheet, StatDef, StatKind, StatOp, StatTable, TestModel, apply};
    use tes3::esp::{Weapon, WeaponType};
    let defs = ["strength", "shortblade", "longblade"]
        .map(|key| StatDef { key: key.into(), kind: StatKind::Value { min: 0.0, cap: None }, group: "test".into(), public: false, label: String::new() });
    let table = StatTable::new(defs.to_vec(), &[]).unwrap();
    let rules = Arc::new(TestModel::default().rules());
    let mut db = RecordDb::new();
    db.register::<Weapon>("WEAP").unwrap();
    let src = db.add_source("test", &[]);
    for (id, weapon_type) in [("zorp_dagger", WeaponType::ShortBladeOneHand), ("zorp_long", WeaponType::LongBladeOneHand)] {
        let data = tes3::esp::WeaponData { weapon_type, chop_max: 9, ..Default::default() };
        db.define(src, RecordId::new(id), Weapon { id: id.into(), data, ..Default::default() }).unwrap();
    }
    let equip = mw_actors::equip::EquipRules::from_db(&db);
    let mut app = App::new();
    app.init_resource::<Time>().add_plugins(sf_stats_bevy::SfStatsPlugin)
        .insert_resource(sf_stats_bevy::StatTableRes(Arc::new(table.clone())))
        .insert_resource(sf_stats_bevy::StatRules(rules.clone()))
        .init_resource::<combat::ModernRules>()
        .init_resource::<combat::CombatTuning>();
    defense::systems(&mut app, defense::DefenseRecords::new(Arc::new(db), equip, 1.0));
    let moves = sf_combat::load(&mw_combat::SWORD_1H, &tests_combat::slot_len).unwrap();
    // (Strength, short blade, long blade) of each.
    for (i, own, values) in [(1, "zorp_dagger", [80.0, 60.0, 0.0]), (2, "zorp_long", [30.0, 60.0, 10.0])] {
        let owner = StatOwner::Actor(ActorKey(u128::from(i)));
        let (inputs, mut s) = (Inputs::default(), Sheet::new(&table));
        let ops = ["strength", "shortblade", "longblade"].iter().zip(values).map(|(k, value)| StatOp::SetBase { stat: table.find(k).unwrap(), value });
        let ctx = ApplyCtx { owner, cause: Cause { kind: CauseKind::Rules, source: None, tick: 0 }, inputs: &inputs };
        assert_eq!(apply(&table, &rules, &mut s, &ops.collect::<Vec<_>>(), &ctx, &mut Vec::new()), 0);
        s.settle(&table, &rules, &inputs, Settle::NewCharacter);
        let fighter = mw_combat::fighter(CharacterId(i), &moves, 1.0, 1.0, (0.3, 1.8), false);
        let person = (Character::record(mw_actors::NPC_KIND, RecordId::new("zorp")), Combatant::new(fighter), CombatSheet::of(owner), Stats::new(owner, s, inputs));
        let npc = app.world_mut().spawn(person).id();
        tests_hit_fx::carries(&mut app, npc, &[own]);
    }
    app.world_mut().run_schedule(FixedUpdate);
    let skill = |i: u64| app.world().resource::<combat::ModernRules>().0.stats[&CharacterId(i)].person.expect("it has a sheet").skill;
    let attack = |i: u64| app.world().resource::<combat::ModernRules>().0.stats[&CharacterId(i)].attack.expect("it has a weapon");
    let (dagger, long) = (attack(1), attack(2));
    assert!((dagger.str_term - 1.3).abs() < 1e-5 && skill(1) == 60.0, "{dagger:?}");
    assert!((long.str_term - 0.8).abs() < 1e-5 && skill(2) == 10.0, "{long:?}");
}

/// A creature's bite takes what its record says (a made-up beast of 2-3), live with `mw.combat.creature_damage.enabled`:
/// off, the flat 10. A clumsy beast's bite is worth
/// the share the original's hit chance gives its Combat value: 40 x 1.25 is 50 %, 1 to 1.5.
#[test]
fn a_creatures_bite_deals_its_records_damage() {
    let bite = |on: bool, combat: f32| {
        let (mut app, player, beast) = beast_of_2_to_3(on, combat);
        next_hit(&mut app, beast, player, 0).damage.total()
    };
    assert!((2.0..=3.0).contains(&bite(true, 200.0)));
    let clumsy = bite(true, 40.0);
    assert!((1.0..=1.5).contains(&clumsy), "{clumsy}");
    assert!((bite(false, 200.0) - 10.0).abs() < 1e-3);
}

/// A shot is worth what it left with, never a roll of its shooter's own attacks, also when a beast that bites for 2-3 shot
/// it; the beast's next bite is its own again.
#[test]
fn a_beasts_shot_deals_the_shots_damage_and_its_next_bite_its_own() {
    let (mut app, player, beast) = beast_of_2_to_3(true, 200.0);
    let from = app.world().resource::<Log>().hits.len();
    land_shot(&mut app, beast, player, 9.0);
    frames(&mut app, 2);
    let shot = sf_action::TagId::of("shot");
    let log = &app.world().resource::<Log>().hits;
    let at = from + log[from..].iter().position(|(_, h)| h.attacker == beast && h.kind == shot).expect("the shot lands");
    assert_eq!((log[at].1.defender, log[at].1.damage.total()), (player, 9.0));
    let bite = next_hit(&mut app, beast, player, at + 1);
    assert!(bite.kind != shot && (2.0..=3.0).contains(&bite.damage.total()), "{bite:?}");
}

/// The player at Strength 50 and with `skill`, no Agility or Luck.
fn skilled(app: &mut App, skill: f32) {
    let who = players_sheet(app);
    set_values(app, who, sheet_of(50.0, 0.0, 0.0, skill));
}

fn by_the_modern_rules(app: &mut App) {
    app.world_mut().resource_mut::<combat::ModernRules>().0.set = mw_combat::modern::RuleSet::Modern;
}

/// The first of the logged hits from `from` on that `by` lands on `on`, waited for.
pub(crate) fn next_hit(app: &mut App, by: Entity, on: Entity, from: usize) -> HitLanded {
    for _ in 0..300 {
        frames(app, 1);
        if let Some((_, h)) = app.world().resource::<Log>().hits.iter().skip(from).find(|(_, h)| h.attacker == by && h.defender == on) {
            return *h;
        }
    }
    panic!("no hit landed");
}

/// `(app, player, beast)`: a made-up beast whose record bites for 2-3, struck once by the player, so it fights back;
/// `on`: `mw.combat.creature_damage.enabled`; `combat`: its Combat value (200 never misses in the original).
fn beast_of_2_to_3(on: bool, combat: f32) -> (App, Entity, Entity) {
    let (mut app, player) = armed_with(|app| {
        stat_table(app);
        mw_walkers_bevy::sight::add::<tests::Statics>(app);
    });
    by_the_modern_rules(&mut app);
    let mut db = RecordDb::new();
    db.register::<tes3::esp::Creature>("CREA").unwrap();
    let src = db.add_source("test", &[]);
    let data = tes3::esp::CreatureData { attack1: (2, 3), ..Default::default() };
    db.define(src, RecordId::new("zorp"), tes3::esp::Creature { id: "zorp".into(), data, ..Default::default() }).unwrap();
    let rules = mw_actors::equip::EquipRules::from_db(&db);
    defense::systems(&mut app, defense::DefenseRecords::new(Arc::new(db), rules, 1.0));
    app.world_mut().resource_mut::<combat::CombatTuning>().creature_damage = on;
    let beast = creature(&mut app, player, 1.2, "zorp", creature_asset(&["Attack1", "Hit1"]));
    set_values(&mut app, beast, sheet_of(50.0, 0.0, 0.0, combat));
    wait_rig(&mut app, "zorp");
    app.world_mut().entity_mut(beast).insert((sf_ai_bevy::AiActor(ActorKey(7)), mw_walkers_bevy::sight::observer(1.8)));
    tap_f(&mut app);
    frames(&mut app, 5);
    strike(&mut app, beast, 1, 6);
    (app, player, beast)
}

/// A shot strikes a peaceful NPC or creature far from any drawn weapon: a fighter on the next tick, at the health of its
/// sheet, and the hit that waited for it lands and names the shooter.
#[test]
fn a_walker_a_shot_struck_becomes_a_fighter_and_takes_the_hit() {
    let (mut app, player) = armed();
    let npc = walker(&mut app, player, 60.0);
    shoot_the_peaceful(app, player, npc);
    let (mut app, player) = armed();
    let crab = creature(&mut app, player, 60.0, "kagouti", creature_asset(&["Attack1", "Hit1"]));
    wait_rig(&mut app, "kagouti");
    shoot_the_peaceful(app, player, crab);
}

fn shoot_the_peaceful(mut app: App, player: Entity, npc: Entity) {
    frames(&mut app, 5);
    assert!(app.world().get::<NpcFighter>(npc).is_none(), "nobody has a weapon out");
    app.world_mut().entity_mut(npc).insert(npc_fighters::StruckByShot);
    frames(&mut app, 2);
    let w = app.world();
    assert!(w.get::<NpcFighter>(npc).is_some() && w.get::<npc_fighters::StruckByShot>(npc).is_none());
    let health = w.get::<Combatant>(npc).unwrap().fighter.vitals.health.cur;
    land_shot(&mut app, player, npc, 9.0);
    frames(&mut app, 2);
    let hit = app.world().resource::<Log>().hits.last().expect("it lands").1;
    assert_eq!((hit.defender, hit.attacker, hit.credit), (npc, player, Some(player)));
    let lost = health - app.world().get::<Combatant>(npc).unwrap().fighter.vitals.health.cur;
    assert!(lost > 0.0 && (lost - hit.damage.total()).abs() < 1e-3, "{lost}");
}

/// `by`'s shot of `damage` reaches `defender`'s chest on the next combat step.
pub(crate) fn land_shot(app: &mut App, by: Entity, defender: Entity, damage: f32) {
    use sf_combat_bevy::{CombatData, LandShot};
    let files = PlayerFiles::from_base();
    let bow = sf_combat::compile(&files.sheet(&files.movesets["bow"]).unwrap(), &|_| Some(1.4)).unwrap();
    app.world_mut().resource_mut::<CombatData>().movesets.insert(bow.clone());
    let player = app.world().get::<NpcFighter>(by).is_none();
    let mut shooter = app.world().get::<Combatant>(by).unwrap().fighter.clone();
    shooter.moveset = bow.key;
    let shot = sf_combat::Shot::of(&app.world().resource::<CombatData>().movesets, &shooter, player, (bow.rule_key("loose"), 0), 1.0, sf_combat::ShotPower::new(damage)).unwrap();
    let at = app.world().get::<ActionBody>(defender).unwrap().loco.position.offset(Vec3::Y);
    app.world_mut().write_message(LandShot { shot, by, defender, at, direction: Vec3::Z });
}

/// The weapon is in the hand while a fighter has somebody to fight, and away again once it is a walker; a bystander promoted by the
/// player's sword leaves its own away.
#[test]
fn a_fighter_has_its_weapon_out_from_its_first_target_to_its_demotion() {
    use sf_character::Readiness;
    use sf_character_bevy::CharacterReadiness;
    use sf_combat_bevy::npc::NpcEngage;
    let (mut app, player) = armed();
    let out = |app: &App, who: Entity| app.world().get::<CharacterReadiness>(who).is_some_and(|r| r.0 == Readiness::Drawn);
    let (foe, bystander) = (walker(&mut app, player, 4.0), walker(&mut app, player, 5.0));
    let me = app.world().get::<ActionCharacter>(player).unwrap().id;
    tap_f(&mut app);
    frames(&mut app, 5);
    assert!([foe, bystander].iter().all(|&e| app.world().get::<NpcFighter>(e).is_some() && !out(&app, e)));
    app.world_mut().entity_mut(foe).insert(NpcEngage { target: Some(me) });
    frames(&mut app, 3);
    assert!(out(&app, foe) && !out(&app, bystander));
    app.world_mut().entity_mut(foe).remove::<NpcEngage>();
    frames(&mut app, 60);
    assert!(out(&app, foe), "still a fighter");
    tap_f(&mut app);
    frames(&mut app, 60 * 8);
    assert!(app.world().get::<NpcFighter>(foe).is_none() && !out(&app, foe), "a walker, its weapon away");
}
