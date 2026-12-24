//! `AI27e` the lamplighter's round ([`crate::lamp_round`]), headless on the drive harness (a flat
//! 40 m navmesh room, the door graph of `cross_goto_tests` for tier 0's routes) with the
//! interaction shell (activation, the light shell). Three lamps start out, a fourth placement is
//! no registered light; the round's four free-time `Use` directives sit above the record wander,
//! the unknown one on top. The player relights the second lamp first. Exact, at tiers 1-2 and at
//! tier 0: the two lamps still out are lit by the lamplighter, the player's lamp changes once (the
//! lamplighter's relight is refused, never a toggle), every directive ends `Completed`, the
//! unknown one with no relight.
#![allow(clippy::default_trait_access, reason = "empty tag lists: this crate has no smallvec dependency")]

use std::collections::HashMap;
use std::sync::Arc;

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_math::{Quat, Vec3};
use mw_ai::MorrowindPolicy;
use sf_ai::{DirectiveId, DirectiveKind, DirectiveSource, DirectiveSpec, DirectiveStatus, GameTime, LampEnv};
use sf_ai_bevy::{AiDirectives, AiLogical};
use sf_controller_bevy::{Dormant, Mover};
use sf_ids::{ActorKey, GameInstant, PlayerKey};
use sf_interaction_bevy::sf_interaction::{
    ClipFamily, Frame, IkTargets, InteractableDef, LIT, LightDef, Occupancy, SlotDef, SlotKind, TagFilter, UserKey,
    VERB_RELIGHT, VERB_SNUFF, VerbDef,
};
use sf_interaction_bevy::{
    ActivateCommand, ActivationSystems, IndexChange, InteractionPlugin, InteractionUser, LightChanged, LightRest, LightSystems, Lights,
};
use sf_nav::DoorState;
use sf_nav_bevy::{NavDoorStates, NavWorldGraph};
use sf_records::RecordId;
use sf_script_bevy::{Activated, ActivationOutcome, PLAYER};
use sf_sky_bevy::GameClock;
use sf_world::PlacementId;
use sf_world_bevy::ActiveWorldspace;

use super::directive_drive_tests::{HZ, body_writes, count_body_writes, spawn, stack};
use super::drive_tests::{app_with, home, nav_ws};
use crate::lamp_round::{GameLamps, LampRoundStats, LampSettings, WalkerLampUse, drive_lamp_uses};
use sf_people_bevy::performer::HostSystems;

const KEY: u128 = 1;
/// The nearest lamp, then the player's, then the last.
const A: PlacementId = PlacementId(40);
const B: PlacementId = PlacementId(41);
const C: PlacementId = PlacementId(42);
/// No registered light (its cell not loaded).
const D: PlacementId = PlacementId(43);
/// A lantern hung 6 m over the floor (`AI27e2`): above the on-navmesh box around its origin.
const H: PlacementId = PlacementId(44);
const MIN: u64 = 60_000;

fn dusk() -> GameInstant {
    GameInstant(19 * 60 * MIN)
}

/// Each lamp's foot, from home.
fn offset(lamp: PlacementId) -> Vec3 {
    match lamp {
        A => Vec3::new(3.0, 0.0, 0.0),
        B => Vec3::new(6.0, 0.0, 4.0),
        H => Vec3::new(3.0, 6.0, 0.0),
        _ => Vec3::new(0.0, 0.0, -4.0),
    }
}

#[derive(Resource, Default)]
struct Seen(Vec<sf_interaction_bevy::sf_interaction::LightChanged>);

/// The scripts' answer: every activation "not handled", so the light default runs.
fn answer(mut activated: MessageReader<Activated>, mut out: MessageWriter<ActivationOutcome>) {
    for a in activated.read() {
        out.write(ActivationOutcome { activation: *a, handled: false });
    }
}

fn gather(mut changes: MessageReader<LightChanged>, mut seen: ResMut<Seen>) {
    seen.0.extend(changes.read().map(|c| c.0));
}

/// A street lamp as the Morrowind adapter defs it (snuff on its light slot, the slotless relight),
/// starting out.
fn lamp() -> Arc<InteractableDef> {
    let slot = SlotDef {
        kind: SlotKind::Light(LightDef { radius_m: 6.0, intensity: 1.0, lit_default: false }),
        local: Frame { translation: Vec3::new(0.0, 2.5, 0.0), rotation: Quat::IDENTITY },
        band: 2.5,
        verb: VerbDef { verb: VERB_SNUFF, priority: 1, requires: TagFilter { all: std::iter::once(LIT).collect(), ..TagFilter::default() } },
        entrances: Default::default(),
        clips: ClipFamily::default(),
        ik: IkTargets::default(),
        reach: 0.0,
        occupancy: Occupancy::Pose,
        control: None,
        users: TagFilter::default(),
        group: None,
        queue: None,
    };
    let relight = VerbDef { verb: VERB_RELIGHT, priority: 1, requires: TagFilter { none: std::iter::once(LIT).collect(), ..TagFilter::default() } };
    Arc::new(InteractableDef {
        id: RecordId::new("test_lamp"),
        slots: vec![slot],
        verbs: std::iter::once(relight).collect(),
        material: None,
        destructible: None,
        carry: None,
        adverts: Vec::new(),
    })
}

/// The harness at dusk with the shell, the three lamps registered and out, and the lamplighter
/// (its record wander only).
fn app() -> (App, Entity) {
    let (graph, id) = super::cross_goto_tests::graph();
    let mut app = app_with(|app| {
        app.add_plugins(InteractionPlugin)
            .insert_resource(GameClock::new(dusk(), 1.0))
            .insert_resource(ActiveWorldspace(Some(nav_ws())))
            .insert_resource(NavWorldGraph(graph))
            .insert_resource(NavDoorStates(HashMap::from([(id, DoorState::Closed)])))
            .init_resource::<AiLogical>()
            .init_resource::<Seen>()
            .add_systems(Update, (answer.before(ActivationSystems::Collect), gather.after(LightSystems)));
    });
    for l in [A, B, C] {
        let owner = app.world_mut().spawn_empty().id();
        let object = Frame { translation: home().offset(offset(l)).to_f64().as_vec3(), rotation: Quat::IDENTITY };
        app.world_mut().write_message(IndexChange::Insert { placement: l, def: lamp(), object, owner, disabled: Default::default() });
    }
    let (e, _) = spawn(&mut app, KEY, vec![]);
    app.update();
    let lights = app.world().resource::<Lights>();
    assert_eq!(lights.len(), 3, "the lamps registered");
    let lamps = GameLamps::new(Some(lights), app.world().get_resource::<ActiveWorldspace>());
    assert!([A, B, C].iter().all(|l| lamps.lamp_out(*l)), "all three start out");
    assert_eq!(lamps.lamp_at(A).map(|l| l.pos), Some(home().offset(offset(A))), "a lamp stands at its foot");
    assert!(lamps.lamp_at(D).is_none() && !lamps.lamp_out(D), "an unregistered placement is no lamp");
    (app, e)
}

/// The round as the dusk edge pushes it (nearest on top): `D`, `A`, `B`, `C`, top first.
fn push_round(app: &mut App) -> [DirectiveId; 4] {
    let now = GameTime::from(app.world().resource::<GameClock>().now);
    let mut store = app.world_mut().resource_mut::<AiDirectives>();
    let stack = store.get_mut(ActorKey(KEY)).expect("a stack");
    let mut events = Vec::new();
    let [c, b, a, d] = [C, B, A, D]
        .map(|l| stack.push(DirectiveSpec::new(DirectiveKind::Use(l), DirectiveSource::Ambient), now, &MorrowindPolicy, &mut events));
    assert!(events.is_empty());
    assert_eq!(stack.serving().map(|s| s.id), Some(d));
    [d, a, b, c]
}

fn player_relights(app: &mut App, lamp: PlacementId) {
    // The player's user, as the player shell gives it (the light default names it as culprit).
    app.world_mut().spawn(InteractionUser { user: UserKey::Player(PlayerKey(1)), actor: PLAYER, priority: 30, tags: Default::default() });
    app.world_mut().write_message(ActivateCommand {
        user: UserKey::Player(PlayerKey(1)),
        actor: PLAYER,
        target: lamp,
        verb: Some(VERB_RELIGHT),
        slot: None,
        priority: 30,
        tags: Default::default(),
    });
    app.update();
    assert_eq!(app.world().resource::<Seen>().0.iter().filter(|c| c.placement == lamp && c.lit).count(), 1, "the player lit it");
}

fn lit(app: &App, lamp: PlacementId) -> bool {
    app.world().resource::<Lights>().get(lamp).is_some_and(|l| l.state.lit)
}

/// The round's end: every lamp lit, the player's changed once, the others once by `culprit`,
/// every directive `Completed`, three relights sent and the unknown one skipped.
fn assert_round_done(app: &App, round: &[DirectiveId; 4], culprit: Option<UserKey>) {
    let lit_now = [A, B, C].map(|l| lit(app, l));
    let stats = *app.world().resource::<LampRoundStats>();
    assert!(lit_now.iter().all(|l| *l), "all three lit: {lit_now:?}, {stats:?}, {:?}", app.world().resource::<Seen>().0);
    let seen = &app.world().resource::<Seen>().0;
    let of = |l: PlacementId| seen.iter().filter(|c| c.placement == l).map(|c| (c.lit, c.culprit)).collect::<Vec<_>>();
    assert_eq!(of(B), [(true, Some(UserKey::Player(PlayerKey(1))))], "the player's lamp: lit once, never toggled");
    assert_eq!(of(A), [(true, culprit)]);
    assert_eq!(of(C), [(true, culprit)]);
    assert!(of(D).is_empty());
    let s = stack(app, KEY);
    for id in round {
        assert_eq!(s.status(*id), DirectiveStatus::Ended, "{id:?} ended");
    }
    assert!(s.iter().all(|d| d.spec.source != DirectiveSource::Ambient), "no free-time directive left");
    assert_eq!(stats, LampRoundStats { relights: 3, skipped: 1, snuffs: 0 });
}

/// The feet's distance from each of `A`, `C` the first frame it shows lit.
fn track(app: &App, feet: sf_coords::WorldPos, relit_from: &mut Vec<f32>) {
    for (i, l) in [A, C].into_iter().enumerate() {
        if lit(app, l) && relit_from.len() == i {
            relit_from.push(home().offset(offset(l)).delta_f32(feet).with_y(0.0).length());
        }
    }
}

#[test]
fn the_lamplighter_walks_the_round_lights_the_lamps_out_and_finishes_each_use() {
    let (mut app, e) = app();
    let round = push_round(&mut app);
    player_relights(&mut app, B);
    let mut relit_from = Vec::new();
    let mut ends = Vec::new();
    for tick in 0..(40 * HZ) {
        app.update();
        let feet = app.world().get::<Mover>(e).unwrap().loco.position;
        assert!(home().delta_f32(feet).is_finite() && home().delta_f32(feet).y.abs() < 0.5, "tick {tick}: off the floor");
        track(&app, feet, &mut relit_from);
        let s = stack(&app, KEY);
        for id in round {
            if s.status(id) == DirectiveStatus::Ended && !ends.contains(&id) {
                ends.push(id);
            }
        }
        if ends.len() == 4 {
            break;
        }
    }
    assert_eq!(ends, round, "the round ends in order");
    // The last relight goes through the activation pipeline in the next frames.
    for _ in 0..3 {
        app.update();
        track(&app, app.world().get::<Mover>(e).unwrap().loco.position, &mut relit_from);
    }
    assert_round_done(&app, &round, Some(UserKey::Actor(ActorKey(KEY))));
    assert_eq!(relit_from.len(), 2);
    assert!(relit_from.iter().all(|m| *m <= 0.6), "relit standing at each lamp: {relit_from:?} m");
    assert!(!app.world().get::<sf_people_bevy::performer::WalkerBody>(e).unwrap().moved(), "the wander takes the actor back");
}

/// Who has no lamp to do keeps an unwritten body; a lamplighter's is written when it sets out and when it is done, not while
/// it walks.
#[test]
fn a_body_is_written_for_a_lamp_only_when_its_ask_changes() {
    let (mut app, e) = app();
    count_body_writes(&mut app, HostSystems::Slot, drive_lamp_uses, HostSystems::Errand);
    let _ = spawn(&mut app, 2, vec![]);
    app.update();
    let idle = body_writes(&app);
    for _ in 0..100 {
        app.update();
    }
    assert_eq!(body_writes(&app) - idle, 0, "nobody has a lamp to do");

    push_round(&mut app);
    for _ in 0..(40 * HZ) {
        app.update();
        if app.world().get::<WalkerLampUse>(e).is_none() && app.world().resource::<LampRoundStats>().relights == 3 {
            break;
        }
    }
    assert_eq!(*app.world().resource::<LampRoundStats>(), LampRoundStats { relights: 3, skipped: 1, snuffs: 0 });
    assert_eq!(body_writes(&app) - idle, 6, "three walks, each taken up and let go; the unknown lamp takes none");
}

#[test]
fn a_tier_zero_lamplighter_lights_the_same_lamps_inside_its_step() {
    let (mut app, e) = app();
    // Out of the processing range: demoted by the tier-0 Enter (its body kept).
    app.world_mut().entity_mut(e).insert(Dormant);
    app.update();
    assert!(app.world().resource::<AiLogical>().contains(ActorKey(KEY)), "demoted");
    let round = push_round(&mut app);
    assert!(app.world_mut().resource_mut::<AiLogical>().wake(ActorKey(KEY)));
    player_relights(&mut app, B);
    for m in 1..=3 {
        app.world_mut().resource_mut::<GameClock>().now = GameInstant(dusk().0 + m * MIN);
        app.update();
        app.update();
    }
    assert!(app.world().resource::<AiLogical>().contains(ActorKey(KEY)), "still tier 0");
    assert_round_done(&app, &round, None);
}

/// Walks a lone `Use(H)` (pushed over the wander) with the lamp walk's hang height set to
/// `hang_max_m`: whether `H` ended lit, the stats, and the feet's horizontal distance from its
/// foot when the use ended.
fn hanging_round(hang_max_m: f32) -> (bool, LampRoundStats, f32) {
    let (mut app, e) = app();
    app.insert_resource(LampSettings { hang_max_m });
    let owner = app.world_mut().spawn_empty().id();
    let object = Frame { translation: home().offset(offset(H)).to_f64().as_vec3(), rotation: Quat::IDENTITY };
    app.world_mut().write_message(IndexChange::Insert { placement: H, def: lamp(), object, owner, disabled: Default::default() });
    app.update();
    let now = GameTime::from(app.world().resource::<GameClock>().now);
    let mut store = app.world_mut().resource_mut::<AiDirectives>();
    let s = store.get_mut(ActorKey(KEY)).expect("a stack");
    let mut events = Vec::new();
    let id = s.push(DirectiveSpec::new(DirectiveKind::Use(H), DirectiveSource::Ambient), now, &MorrowindPolicy, &mut events);
    let mut ended_at = None;
    for _ in 0..(20 * HZ) {
        app.update();
        if ended_at.is_none() && stack(&app, KEY).status(id) == DirectiveStatus::Ended {
            let feet = app.world().get::<Mover>(e).unwrap().loco.position;
            ended_at = Some(home().offset(offset(H)).delta_f32(feet).with_y(0.0).length());
        }
        if ended_at.is_some() && lit(&app, H) {
            break;
        }
    }
    for _ in 0..3 {
        app.update();
    }
    let ended_at = ended_at.expect("the use ended");
    (lit(&app, H), *app.world().resource::<LampRoundStats>(), ended_at)
}

/// `AI27e2`: a lantern 6 m over the floor has no navmesh in the box around it; the walk looks
/// under it, stands at its foot and lights it. With the hang height at the box's own reach (4 m,
/// the walk before `AI27e2`) it finds no ground and finishes the use unlit.
#[test]
fn a_lantern_hung_over_bare_ground_is_lit_from_the_ground_under_it() {
    let (lit_now, stats, from) = hanging_round(LampSettings::default().hang_max_m);
    assert!(lit_now, "lit: {stats:?}");
    assert_eq!(stats, LampRoundStats { relights: 1, skipped: 0, snuffs: 0 });
    assert!(from <= 0.6, "relit standing under it: {from} m");
    let (lit_now, stats, _) = hanging_round(sf_nav::DEFAULT_EXTENT.y);
    assert!(!lit_now);
    assert_eq!(stats, LampRoundStats { relights: 0, skipped: 1, snuffs: 0 });
}

const HOUR: u64 = 60 * MIN;

/// `AI27g`: the lamplighter at tier 0 with the free-time rules (night 19:00-06:00, its round
/// `A`, `B`, `C`, lamps dark by day or not), the three lamps lit at 05:00 of day 1, then the clock
/// skipped (a wait, fast-forwarded) to noon, 22:00 and 05:00 of day 2: at each, which lamps are lit
/// and the round's stats.
fn day_of_lamps(dark_by_day: bool) -> Vec<(u64, [bool; 3], LampRoundStats)> {
    use sf_calendar::{Calendar, CalendarView};
    let (mut app, e) = app();
    for l in [A, B, C] {
        app.world_mut().write_message(LightRest { placement: l, lit: true });
    }
    app.world_mut().resource_mut::<GameClock>().now = GameInstant(29 * HOUR);
    let rules = mw_ai::MorrowindAmbientRules::new(sf_ai::NightEdges { dusk_h: 19.0, dawn_h: 6.0 }, std::collections::BTreeSet::new())
        .with_round(ActorKey(KEY), vec![A, B, C])
        .with_dark_by_day(dark_by_day);
    app.insert_resource(sf_ai_bevy::AiAmbient::new(rules, CalendarView::new(&Calendar::default()).expect("a calendar")));
    app.init_resource::<sf_ai_bevy::AiTimeSkips>();
    app.world_mut().entity_mut(e).insert(Dormant);
    app.update();
    assert!(app.world().resource::<AiLogical>().contains(ActorKey(KEY)), "demoted");
    assert!([A, B, C].iter().all(|l| lit(&app, *l)), "lit at 05:00");
    let mut out = Vec::new();
    for to in [36, 46, 53] {
        let from = app.world().resource::<GameClock>().now;
        app.world_mut().resource_mut::<GameClock>().now = GameInstant(to * HOUR);
        app.world_mut().resource_mut::<sf_ai_bevy::AiTimeSkips>().record(from, GameInstant(to * HOUR));
        for _ in 0..3 {
            app.update();
        }
        assert!(app.world().resource::<AiLogical>().contains(ActorKey(KEY)), "still tier 0 at {to} h");
        out.push((to % 24, [A, B, C].map(|l| lit(&app, l)), *app.world().resource::<LampRoundStats>()));
    }
    out
}

/// `AI27g` over a fast-forwarded day: with lamps dark by day the dawn round puts the three lamps
/// out (noon: all out, three snuffs), the dusk round lights them again (22:00: all lit, three
/// relights), and they are still lit before the next dawn; with the switch off (Classic) they stay
/// lit all day and the lamplighter never touches them.
#[test]
fn street_lamps_dark_by_day_go_out_at_dawn_and_light_at_dusk() {
    let s = |relights, snuffs| LampRoundStats { relights, snuffs, skipped: 0 };
    assert_eq!(
        day_of_lamps(true),
        vec![(12, [false; 3], s(0, 3)), (22, [true; 3], s(3, 3)), (5, [true; 3], s(3, 3))],
        "dark by day"
    );
    assert_eq!(day_of_lamps(false), vec![(12, [true; 3], s(0, 0)), (22, [true; 3], s(0, 0)), (5, [true; 3], s(0, 0))], "Classic");
}
