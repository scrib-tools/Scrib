//! Headless App tests of the search mode (`AI8f2`, [`crate::search`]) on the wander drive's harness
//! ([`super::drive_tests`]: the real [`super::drive`] over a flat 40 m navmesh room) plus
//! `sf_ai_bevy`'s perception plugin (its clock, settings and meter decay). The walker is an observer
//! as `attach` makes it; its meter is raised to a band with `raise_to_floor` (what a loaded search
//! does), so the tests need no sight target.

use bevy_app::App;
use bevy_math::Vec3;
use sf_ai::{AwarenessBand, LastSeen, PerceptTarget};
use sf_ai_bevy::{AiActor, AiAwareness, AiPerceptClock, AiPerceptionSettings, AiSightPlugin};
use sf_controller_bevy::{MoveIntent, Mover, MoverParams};
use sf_coords::WorldPos;
use sf_ids::{ActorKey, PlayerKey};
use sf_nav::QueryFilter;
use sf_nav_bevy::NavCorridor;

use super::drive_tests::{Floor, SPEED, app_with, home, nav_ws, spawn_wanderer, wrap};
use super::{ActorSpace, Walker};
use crate::reaction::{Phase, Reaction};
use crate::search::Searcher;

/// Fixed ticks per second (the harness's 60 Hz).
pub(super) const HZ: usize = 60;
pub(super) const TARGET: PerceptTarget = PerceptTarget::Player(PlayerKey(1));
/// The last known position: 6 m east of the wanderer's home.
const LKP_OFFSET: Vec3 = Vec3::new(6.0, 0.0, 0.0);
/// A short search for the tests, s.
const TTL_S: f32 = 20.0;
/// [`TTL_S`] in ticks.
const TTL_TICKS: usize = 20 * HZ;

/// `ticks` in seconds.
fn secs(ticks: usize) -> f32 {
    f32::from(u16::try_from(ticks).unwrap()) / 60.0
}

/// The drive harness with perception; `hold_band` turns awareness decay off (the band stays
/// until the test changes it).
pub(super) fn app(hold_band: bool) -> App {
    let mut app = app_with(|app| {
        app.add_plugins(AiSightPlugin::<Floor>::default());
    });
    let mut s = app.world_mut().resource_mut::<AiPerceptionSettings>();
    s.search.search_ttl_s = TTL_S;
    if hold_band {
        s.awareness.decay_delay_s = 1.0e6;
    }
    app
}

fn spawn(app: &mut App) -> bevy_ecs::entity::Entity {
    let e = spawn_wanderer(app, &nav_ws(), home(), 1, 11);
    app.world_mut()
        .entity_mut(e)
        .insert((AiActor(ActorKey(1)), crate::sight::observer(MoverParams::default().height), sf_ai_bevy::AiWatchful));
    e
}

/// An NPC on post facing `yaw`: as `attach` makes one with `AI_W` distance 0 (a guard), or as a level's script leaves one.
fn spawn_stationary(app: &mut App, yaw: f32, scripted: bool) -> bevy_ecs::entity::Entity {
    let e = spawn_stationary_at(app, home(), yaw, 2);
    if !scripted {
        let wander = mw_ai::Wander { distance: 0.0, duration_hours: 0.0, game_hour: 0, idle_chances: [0; 8], repeat: true };
        let at = sf_world::Location::new(nav_ws(), home());
        app.world_mut().entity_mut(e).insert(super::new_walker(e, wander, (&at, yaw), SPEED, None, None));
    }
    e
}

/// A standing NPC without a `Walker` (a level's scripted actor) at `post`, facing `yaw`, actor key `key`: mover, corridor,
/// reactions and sight.
pub(super) fn spawn_stationary_at(app: &mut App, post: WorldPos, yaw: f32, key: u128) -> bevy_ecs::entity::Entity {
    let ws = nav_ws();
    let filter = QueryFilter::for_class(&mw_bake::nav::areas(), mw_bake::nav::HUMANOID);
    app.world_mut()
        .spawn((
            Mover::new(post, yaw, MoverParams::default(), WorldPos::ORIGIN),
            MoveIntent::default(),
            ActorSpace(ws.clone()),
            NavCorridor::new(ActorKey(key), mw_bake::nav::HUMANOID, ws, SPEED).with_filter(filter),
            Reaction::new(SPEED),
            AiActor(ActorKey(key)),
            crate::sight::observer(MoverParams::default().height), sf_ai_bevy::AiWatchful,
        ))
        .id()
}

/// What [`run_search_and_return`] saw.
struct Episode {
    post: (WorldPos, f32),
    /// Farthest planar distance from the post, m.
    farthest: f32,
    /// Ticks after the raise when the search ended and when the reaction handed back.
    search_end: usize,
    hand_back: usize,
    /// Planar drift after the hand-back, m (a stationary actor stays put).
    drift_after: f32,
}

/// Raises Searching on a settled `e`, runs the ttl plus 30 s and records the search, the walk back
/// and the hand-back.
fn run_search_and_return(app: &mut App, e: bevy_ecs::entity::Entity) -> Episode {
    for _ in 0..30 {
        app.update();
    }
    let mover = app.world().get::<Mover>(e).unwrap();
    let post = (mover.loco.position, mover.loco.motion.yaw);
    assert_eq!(app.world().get::<Reaction>(e).unwrap().phase(), Phase::Routine);
    raise(app, e, AwarenessBand::Searching);
    let (mut farthest, mut search_end, mut hand_back, mut at_hand_back, mut drift_after) = (0.0_f32, None, None, None, 0.0_f32);
    for tick in 0..(TTL_TICKS + 30 * HZ) {
        app.update();
        let (pos, _) = sane(app, e, tick);
        farthest = farthest.max(planar(pos, post.0));
        let world = app.world();
        let searching = world.get::<Searcher>(e).unwrap().is_searching();
        let reaction = world.get::<Reaction>(e).unwrap();
        if tick == 0 {
            assert!(searching && reaction.owns(), "the search did not pre-empt the routine at once");
            assert_eq!(reaction.anchor(), Some(post), "the anchor is not where the routine was pre-empted");
        }
        if !searching && search_end.is_none() {
            search_end = Some(tick);
        }
        if search_end.is_some() && hand_back.is_none() && !reaction.owns() {
            hand_back = Some(tick);
            at_hand_back = Some(pos);
        }
        if let Some(p) = at_hand_back {
            drift_after = drift_after.max(planar(pos, p));
        }
    }
    Episode {
        post,
        farthest,
        search_end: search_end.expect("the search never ended"),
        hand_back: hand_back.expect("the reaction never handed back"),
        drift_after,
    }
}

pub(super) fn lkp() -> WorldPos {
    home().offset(LKP_OFFSET)
}

/// Raises `e`'s awareness of [`TARGET`] to `band`'s floor at [`lkp`] (a sighting: confidence 1).
pub(super) fn raise(app: &mut App, e: bevy_ecs::entity::Entity, band: AwarenessBand) {
    let now = app.world().resource::<AiPerceptClock>().clock();
    let cfg = app.world().resource::<AiPerceptionSettings>().awareness;
    let seen = LastSeen { pos: lkp(), tick: now.tick, velocity: Vec3::ZERO, confidence: 1.0 };
    let mut meter = app.world_mut().get_mut::<AiAwareness>(e).unwrap();
    let _ = meter.0.raise_to_floor(&cfg, TARGET, band, seen, now);
    assert_eq!(meter.0.band(TARGET), band);
}

/// Clears `e`'s awareness (every band drops to Unaware at once).
pub(super) fn clear(app: &mut App, e: bevy_ecs::entity::Entity) {
    *app.world_mut().get_mut::<AiAwareness>(e).unwrap() = AiAwareness::default();
}

pub(super) fn planar(a: WorldPos, b: WorldPos) -> f32 {
    a.delta_f32(b).with_y(0.0).length()
}

/// Sanity of one tick: finite, on the floor, inside the room.
fn sane(app: &App, e: bevy_ecs::entity::Entity, tick: usize) -> (WorldPos, f32) {
    let mover = app.world().get::<Mover>(e).unwrap();
    let pos = mover.loco.position;
    let off = home().delta_f32(pos);
    assert!(off.is_finite() && mover.loco.motion.yaw.is_finite(), "tick {tick}: NaN");
    assert!(off.y.abs() < 0.5, "tick {tick}: left the floor ({off:?})");
    (pos, mover.loco.motion.yaw)
}

#[test]
fn a_searching_walker_goes_to_the_lkp_looks_widens_and_gives_up_at_ttl() {
    let mut app = app(true);
    let e = spawn(&mut app);
    for _ in 0..30 {
        app.update();
    }
    raise(&mut app, e, AwarenessBand::Searching);
    let arrivals_before = app.world().get::<Walker>(e).unwrap().driver.arrival_count();

    let mut first_search_tick = None;
    let mut lkp_tick = None;
    let mut lkp_dist = f32::NAN;
    let mut yaw_at_lkp = None;
    let mut turned = 0.0_f32;
    let mut max_from_lkp = 0.0_f32;
    let mut end_tick = None;
    let ttl_ticks = TTL_TICKS;
    // ttl plus 30 s of wander after it.
    for tick in 0..(ttl_ticks + 30 * HZ) {
        app.update();
        let (pos, yaw) = sane(&app, e, tick);
        let s = app.world().get::<Searcher>(e).unwrap();
        if s.is_searching() {
            first_search_tick.get_or_insert(tick);
            max_from_lkp = max_from_lkp.max(planar(pos, lkp()));
            if lkp_tick.is_none() && s.stats.reached >= 1 {
                lkp_tick = Some(tick);
                lkp_dist = planar(pos, lkp());
                yaw_at_lkp = Some(yaw);
            }
            if let Some(y0) = yaw_at_lkp
                && s.stats.reached == 1
            {
                turned = turned.max(wrap(yaw - y0).abs());
            }
        } else if first_search_tick.is_some() && end_tick.is_none() {
            end_tick = Some(tick);
        }
    }
    let world = app.world();
    let s = world.get::<Searcher>(e).unwrap();
    let walker = world.get::<Walker>(e).unwrap();
    let stats = s.stats;
    let (first, lkp_tick, end) = (first_search_tick.unwrap(), lkp_tick.unwrap(), end_tick.unwrap());
    let wander_arrivals = walker.driver.arrival_count() - arrivals_before;
    println!(
        "AI8f2 search: started tick {first}, LKP at tick {lkp_tick} ({lkp_dist:.2} m off, {:.1} s), turned \
         {turned:.2} rad there, {} goals / {} reached / {} failed, {} looks, max {max_from_lkp:.1} m from the LKP, \
         ended tick {end} (ttl {ttl_ticks}), {wander_arrivals} wander arrivals after",
        secs(lkp_tick),
        stats.goals,
        stats.reached,
        stats.failed,
        stats.looks,
    );
    assert_eq!(first, 0, "the search did not interrupt the wander at once");
    assert!(lkp_dist <= 1.0, "reached the LKP {lkp_dist} m off");
    assert!(lkp_tick < ttl_ticks, "never reached the LKP before the ttl");
    assert!(turned > 0.5, "no look-around at the LKP ({turned} rad)");
    assert!(stats.looks >= 1, "{stats:?}");
    assert!(stats.reached >= 2, "no ring point visited: {stats:?}");
    // Radii only grow: the farthest ring is r(ttl) = error + widen x ttl (confidence 1).
    let r_max = 3.0 + 0.5 * TTL_S;
    assert!(max_from_lkp <= r_max + 1.0, "{max_from_lkp} m from the LKP (r(ttl) = {r_max})");
    assert_eq!((stats.started, stats.gave_up, stats.dropped), (1, 1, 0), "{stats:?}");
    // Gave up within a tick of the ttl (perception and drive tick together).
    assert!(end.abs_diff(ttl_ticks) <= 2, "ended on tick {end}, ttl {ttl_ticks}");
    // The band is still Searching (decay held): no restart without fresh evidence; wander resumed.
    assert_eq!(world.get::<AiAwareness>(e).unwrap().0.band(TARGET), AwarenessBand::Searching);
    assert!(wander_arrivals >= 1, "the wander did not resume after the search");
    // AI8i: the wanderer walked back to where the search pre-empted its wander first.
    let r = world.get::<Reaction>(e).unwrap();
    assert_eq!((r.stats.preempted, r.stats.returns, r.stats.returned), (1, 1, 1), "{:?}", r.stats);
    assert_eq!(r.phase(), Phase::Routine);
}

#[test]
fn a_curious_walker_looks_without_searching_then_wanders_once_the_band_clears() {
    // AI8h2: Curious pauses the wander to turn toward the LKP (no search); a cleared band returns
    // to the anchor and the wander resumes.
    let mut app = app(true);
    let e = spawn(&mut app);
    for _ in 0..30 {
        app.update();
    }
    raise(&mut app, e, AwarenessBand::Curious);
    let mut reacted = false;
    for tick in 0..(3 * HZ) {
        app.update();
        sane(&app, e, tick);
        assert!(!app.world().get::<Searcher>(e).unwrap().is_searching(), "tick {tick}: a Curious walker searched");
        reacted |= app.world().get::<Reaction>(e).unwrap().phase() == Phase::React;
    }
    assert!(reacted, "a Curious walker never reacted");
    clear(&mut app, e);
    let before = app.world().get::<Walker>(e).unwrap().driver.arrival_count();
    for tick in 0..(30 * HZ) {
        app.update();
        sane(&app, e, tick);
    }
    let world = app.world();
    let arrivals = world.get::<Walker>(e).unwrap().driver.arrival_count() - before;
    let r = world.get::<Reaction>(e).unwrap();
    assert_eq!(world.get::<Searcher>(e).unwrap().stats.started, 0);
    assert_eq!((r.phase(), r.stats.returned), (Phase::Routine, 1), "{:?}", r.stats);
    assert!(arrivals >= 1, "the wander did not resume ({arrivals} arrivals in 30 s)");
}

#[test]
fn a_running_search_holds_searching_to_its_ttl_then_decays_out_and_wanders() {
    // AI8f3. Default decay alone would leave the Searching floor after decay_delay_s + hysteresis /
    // decay_searching (3 + 0.05 / 0.02 = 5.5 s), before the 20 s ttl: the search holds the band
    // instead; once it gives up the entry decays out in 0.05 / 0.02 = 2.5 s (the delay is long past).
    let mut app = app(false);
    let e = spawn(&mut app);
    for _ in 0..30 {
        app.update();
    }
    raise(&mut app, e, AwarenessBand::Searching);
    let cfg = app.world().resource::<AiPerceptionSettings>().awareness;
    let before = app.world().get::<Walker>(e).unwrap().driver.arrival_count();
    let (mut end_tick, mut exit_tick, mut arrivals_at_exit) = (None, None, 0);
    for tick in 0..(TTL_TICKS + 30 * HZ) {
        app.update();
        sane(&app, e, tick);
        let world = app.world();
        let searching = world.get::<Searcher>(e).unwrap().is_searching();
        let entry = world.get::<AiAwareness>(e).unwrap().0.get(TARGET).copied();
        let band = entry.map_or(AwarenessBand::Unaware, |a| a.band);
        if tick == 0 {
            assert!(searching, "the search did not start");
        }
        if searching {
            let a = entry.expect("a searched target is tracked");
            assert!(a.search_held(), "tick {tick}: the search does not hold its entry");
            assert!(
                a.band == AwarenessBand::Searching && a.level >= cfg.searching,
                "tick {tick}: the band decayed under a running search ({a:?})"
            );
        } else if end_tick.is_none() {
            end_tick = Some(tick);
        }
        if let Some(end) = end_tick {
            assert!(!searching, "tick {tick}: searched again without fresh evidence");
            assert!(entry.is_none_or(|a| !a.search_held()), "tick {tick}: the hold outlived the search");
            if tick == end {
                assert_eq!(band, AwarenessBand::Searching, "the band left before the search gave up");
            }
            if band != AwarenessBand::Searching && exit_tick.is_none() {
                exit_tick = Some(tick);
                arrivals_at_exit = world.get::<Walker>(e).unwrap().driver.arrival_count() - before;
            }
        }
    }
    let world = app.world();
    let stats = world.get::<Searcher>(e).unwrap().stats;
    let end = end_tick.expect("the search never ended");
    let exit = exit_tick.expect("the band never decayed out of Searching");
    let arrivals = world.get::<Walker>(e).unwrap().driver.arrival_count() - before;
    println!(
        "AI8f3 hold: search gave up on tick {end} ({:.2} s, ttl {TTL_TICKS}), band left Searching on tick {exit} \
         ({:.2} s after), {stats:?}, {arrivals_at_exit} -> {arrivals} wander arrivals",
        secs(end),
        secs(exit - end),
    );
    assert_eq!((stats.started, stats.gave_up, stats.dropped), (1, 1, 0), "{stats:?}");
    assert!(end.abs_diff(TTL_TICKS) <= 2, "ended on tick {end}, ttl {TTL_TICKS}");
    // 2.5 s = 150 ticks of decay from the release tick (f32 steps: within a tick).
    assert!((149..=152).contains(&(exit - end)), "left Searching {} ticks after the give-up", exit - end);
    assert!(arrivals >= 1, "the wander did not resume");
}

#[test]
fn a_level_actor_searches_after_its_script_takes_over() {
    // AI47c (failing first): the perception lab's search guard never left his post in the owner
    // run. Level actors get their walker from `attach` like any NPC (the lab's `imperial guard` has
    // AI_W distance 2000, so a `Walker` + `NavCorridor` + observer), then
    // `mw_exterior_bevy::level::actors::script` (its `try_remove::<(Walker, Avoider)>()`) drops the
    // wander for its `ActorScript`. This does exactly that removal on the harness walker, raises
    // Searching at the LKP 6 m away and expects him to walk there within 10 s (AI8i: the reaction
    // layer runs without a `Walker`), then to walk back to his post.
    let mut app = app(true);
    let e = spawn(&mut app);
    // `script` runs on `Added<Mover>`, before the walker's first drive tick (it is still `Dormant`).
    app.world_mut().entity_mut(e).remove::<(Walker, sf_controller_bevy::Avoider)>();
    for _ in 0..30 {
        app.update();
    }
    let post = app.world().get::<Mover>(e).unwrap().loco.position;
    raise(&mut app, e, AwarenessBand::Searching);
    let mut moved = 0.0_f32;
    for tick in 0..(10 * HZ) {
        app.update();
        let (pos, _) = sane(&app, e, tick);
        moved = moved.max(planar(pos, post));
    }
    let stats = app.world().get::<Searcher>(e).unwrap().stats;
    println!("AI47c: level actor after its script: {stats:?}, moved {moved:.2} m from the post");
    assert!(stats.started >= 1, "the search never started on a scripted level actor: {stats:?}");
    assert!(moved > 3.0, "the scripted level actor stayed at his post (moved {moved:.2} m)");
    for _ in 0..(TTL_TICKS + 20 * HZ) {
        app.update();
    }
    let world = app.world();
    let (r, pos) = (world.get::<Reaction>(e).unwrap(), world.get::<Mover>(e).unwrap().loco.position);
    println!("AI8i: level actor back {:.2} m from his post, {:?}", planar(pos, post), r.stats);
    assert_eq!((r.stats.returned, r.phase()), (1, Phase::Routine), "{:?}", r.stats);
    assert!(planar(pos, post) <= 0.5, "{:.2} m from his post", planar(pos, post));
}

#[test]
fn a_stationary_npc_searches_then_walks_back_to_its_post_and_facing() {
    for scripted in [false, true] {
        searches_then_walks_back(scripted);
    }
}

fn searches_then_walks_back(scripted: bool) {
    let mut app = app(true);
    let e = spawn_stationary(&mut app, 2.0, scripted);
    let ep = run_search_and_return(&mut app, e);
    let world = app.world();
    let (mover, r) = (world.get::<Mover>(e).unwrap(), world.get::<Reaction>(e).unwrap());
    let stats = world.get::<Searcher>(e).unwrap().stats;
    let (back, yaw_off) = (planar(mover.loco.position, ep.post.0), wrap(mover.loco.motion.yaw - ep.post.1).abs());
    let tol = sf_ai::ExecConfig::default().face_tolerance_rad;
    println!(
        "AI8i stationary: moved {:.1} m, search ended tick {} (ttl {TTL_TICKS}), handed back tick {} ({:.1} s of \
         return), back {back:.2} m / {yaw_off:.3} rad off the post, drift after {:.3} m, {stats:?}, {:?}",
        ep.farthest,
        ep.search_end,
        ep.hand_back,
        secs(ep.hand_back - ep.search_end),
        ep.drift_after,
        r.stats,
    );
    assert_eq!((stats.started, stats.gave_up), (1, 1), "{stats:?}");
    assert!(stats.reached >= 1, "never reached the LKP: {stats:?}");
    assert!(ep.farthest > 3.0, "stayed at the post ({:.2} m)", ep.farthest);
    assert!(ep.search_end.abs_diff(TTL_TICKS) <= 2, "search ended on tick {}", ep.search_end);
    assert_eq!((r.stats.preempted, r.stats.returns, r.stats.returned, r.stats.return_failed), (1, 1, 1, 0), "{:?}", r.stats);
    assert_eq!(r.phase(), Phase::Routine);
    assert!(back <= 0.5, "{back:.2} m from the post");
    assert!(yaw_off <= tol + 0.02, "facing {yaw_off:.3} rad off the post's (tolerance {tol})");
    assert!(ep.drift_after < 0.1, "moved {:.3} m after the hand-back", ep.drift_after);
}

#[test]
fn a_stationary_npc_faces_a_curious_stimulus_steps_toward_a_suspicious_one_then_returns() {
    // AI8h2 (owner, perception lab: "no guard is ever moving"): Curious turns a guard on post
    // toward the LKP without leaving it; Suspicious walks him one react_step_m toward the LKP and
    // turns him to it; a cleared band walks him back to his post and facing.
    for scripted in [false, true] {
        faces_then_returns(scripted);
    }
}

fn faces_then_returns(scripted: bool) {
    let mut app = app(true);
    // Facing away from the LKP (6 m east, yaw ~ +pi/2).
    let e = spawn_stationary(&mut app, -1.5, scripted);
    for _ in 0..30 {
        app.update();
    }
    let mover = app.world().get::<Mover>(e).unwrap();
    let post = (mover.loco.position, mover.loco.motion.yaw);
    let tol = sf_ai::ExecConfig::default().face_tolerance_rad;
    let step = app.world().resource::<AiPerceptionSettings>().react.step_m;
    let facing_off = |pos: WorldPos, yaw: f32| wrap(yaw - sf_ai::yaw_toward(pos, lkp()).unwrap()).abs();

    raise(&mut app, e, AwarenessBand::Curious);
    let mut drift = 0.0_f32;
    for tick in 0..(3 * HZ) {
        app.update();
        let (pos, _) = sane(&app, e, tick);
        drift = drift.max(planar(pos, post.0));
    }
    let (pos, yaw) = sane(&app, e, 0);
    let curious_off = facing_off(pos, yaw);
    let phase = app.world().get::<Reaction>(e).unwrap().phase();

    let d0 = planar(pos, lkp());
    raise(&mut app, e, AwarenessBand::Suspicious);
    for tick in 0..(6 * HZ) {
        app.update();
        sane(&app, e, tick);
    }
    let (pos, yaw) = sane(&app, e, 0);
    let (d1, suspicious_off) = (planar(pos, lkp()), facing_off(pos, yaw));
    let suspicious_phase = app.world().get::<Reaction>(e).unwrap().phase();

    clear(&mut app, e);
    for tick in 0..(15 * HZ) {
        app.update();
        sane(&app, e, tick);
    }
    let world = app.world();
    let (mover, r) = (world.get::<Mover>(e).unwrap(), world.get::<Reaction>(e).unwrap());
    let (back, yaw_off) = (planar(mover.loco.position, post.0), wrap(mover.loco.motion.yaw - post.1).abs());
    let search = world.get::<Searcher>(e).unwrap().stats;
    println!(
        "AI8h2 stationary: Curious {curious_off:.3} rad off the LKP, drift {drift:.3} m ({phase:?}); Suspicious \
         {d0:.2} -> {d1:.2} m from the LKP (step {step}), {suspicious_off:.3} rad off ({suspicious_phase:?}); \
         back {back:.2} m / {yaw_off:.3} rad off the post, {:?}",
        r.stats,
    );
    assert_eq!(phase, Phase::React, "Curious did not pre-empt the post");
    assert!(curious_off <= tol + 0.02, "Curious: facing {curious_off:.3} rad off the LKP (tolerance {tol})");
    assert!(drift < 0.3, "Curious left the post ({drift:.2} m)");
    assert_eq!(suspicious_phase, Phase::React);
    assert!((d0 - d1 - step).abs() <= 1.0, "Suspicious stepped {:.2} m toward the LKP (step {step})", d0 - d1);
    assert!(suspicious_off <= tol + 0.02, "Suspicious: facing {suspicious_off:.3} rad off the LKP");
    assert_eq!(search.started, 0, "a Curious / Suspicious NPC searched: {search:?}");
    assert_eq!((r.stats.preempted, r.stats.returned, r.stats.return_failed), (1, 1, 0), "{:?}", r.stats);
    assert!(r.stats.reacts >= 2, "{:?}", r.stats);
    assert_eq!(r.phase(), Phase::Routine);
    assert!(back <= 0.5, "{back:.2} m from the post");
    assert!(yaw_off <= tol + 0.02, "facing {yaw_off:.3} rad off the post's (tolerance {tol})");
}

/// Two guards on post 3 m apart searching the same LKP 6 m away, with avoidance on or off: the
/// smallest planar distance between them over the search and the walk back, whether both walked
/// with a lent `Avoider`, and whether both had it back off after the hand-back.
fn two_guards_search_one_lkp(avoidance: bool) -> (f32, bool, bool) {
    let mut app = app(false);
    app.world_mut().resource_mut::<sf_controller_bevy::ControllerSettings>().avoidance = avoidance;
    let guards = [
        spawn_stationary_at(&mut app, home().offset(Vec3::new(0.0, 0.0, -1.5)), 0.0, 2),
        spawn_stationary_at(&mut app, home().offset(Vec3::new(0.0, 0.0, 1.5)), 0.0, 3),
    ];
    for _ in 0..30 {
        app.update();
    }
    for &g in &guards {
        raise(&mut app, g, AwarenessBand::Searching);
    }
    let (mut min, mut lent) = (f32::MAX, [false; 2]);
    for tick in 0..(TTL_TICKS + 30 * HZ) {
        app.update();
        let (a, _) = sane(&app, guards[0], tick);
        let (b, _) = sane(&app, guards[1], tick);
        min = min.min(planar(a, b));
        for (i, &g) in guards.iter().enumerate() {
            lent[i] |= app.world().get::<sf_controller_bevy::Avoider>(g).is_some();
        }
    }
    let world = app.world();
    let handed_back = guards.iter().all(|&g| {
        let r = world.get::<Reaction>(g).unwrap();
        r.phase() == Phase::Routine && !r.lent_avoider() && world.get::<sf_controller_bevy::Avoider>(g).is_none()
    });
    (min, lent == [true; 2], handed_back)
}

#[test]
fn two_guards_searching_one_lkp_avoid_each_other_and_give_the_avoider_back() {
    // AI8j: the reaction walks of an actor without a `Walker` (a level's script) borrow an `Avoider` (ORCA, reactive) as a wanderer
    // walks with one, so two guards sent to the same LKP never walk through each other; the
    // control run without avoidance overlaps (the test can fail).
    let radius = MoverParams::default().radius;
    let (min_on, lent, handed_back) = two_guards_search_one_lkp(true);
    let (min_off, ..) = two_guards_search_one_lkp(false);
    println!("AI8j: two guards, one LKP: min distance {min_on:.3} m with avoidance, {min_off:.3} m without (radii sum {:.2})", 2.0 * radius);
    assert!(lent, "a guard walked without a lent Avoider");
    assert!(handed_back, "the lent Avoider outlived the hand-back");
    assert!(min_on >= 2.0 * radius - 0.05, "the guards overlapped: {min_on:.3} m < {:.2} m", 2.0 * radius);
    assert!(min_off < 2.0 * radius - 0.05, "control: without avoidance they never overlapped ({min_off:.3} m)");
}

/// Ticks per measured arm of [`reaction_crowd_tick_cost`].
const CROWD_TICKS: usize = 300;

/// Mean wall time of `CROWD_TICKS` updates (one fixed tick each), µs.
fn us_per_tick(app: &mut App) -> f64 {
    let t = std::time::Instant::now();
    for _ in 0..CROWD_TICKS {
        app.update();
    }
    t.elapsed().as_secs_f64() * 1.0e6 / f64::from(u16::try_from(CROWD_TICKS).unwrap())
}

#[test]
#[ignore = "measurement: per-tick cost of a Balmora-sized crowd of stationary NPCs (idle corridors, react)"]
fn reaction_crowd_tick_cost() {
    // AI8j: 60 NPCs on post (roughly Balmora's awake exterior crowd) in an 8 x 8 grid 2.5 m apart:
    // their idle corridors and `react` every tick, then all searching one LKP (corridors walking,
    // lent avoiders). Whole-app update time minus the empty app's, test profile.
    let mut app = app(true);
    let empty = us_per_tick(&mut app);
    let mut crowd = Vec::new();
    for i in 0..60_u16 {
        let (x, z) = (f32::from(i % 8) * 2.5 - 8.75, f32::from(i / 8) * 2.5 - 8.75);
        crowd.push(spawn_stationary_at(&mut app, home().offset(Vec3::new(x, 0.0, z)), 0.0, 100 + u128::from(i)));
    }
    for _ in 0..30 {
        app.update();
    }
    let idle = us_per_tick(&mut app);
    for &e in &crowd {
        raise(&mut app, e, AwarenessBand::Searching);
    }
    let searching = us_per_tick(&mut app);
    let lent = crowd.iter().filter(|&&e| app.world().get::<sf_controller_bevy::Avoider>(e).is_some()).count();
    println!(
        "AI8j crowd (60 on post, test profile): empty {empty:.0} us/tick, idle {idle:.0} us/tick (+{:.1} us/NPC), all searching {searching:.0} us/tick (+{:.1} us/NPC), {lent} lent avoiders",
        (idle - empty) / 60.0,
        (searching - empty) / 60.0,
    );
}

/// `AIM`: the tier-2 counts the sweep times ([`tier2_cap_sweep`]); the spec's 32-256.
const SWEEP_COUNTS: [u16; 8] = [32, 48, 64, 96, 128, 160, 192, 256];

/// Mean µs per tick of `n` tier-2 wanderers ([`spawn_wanderer`]: wander drive, corridor, ORCA
/// avoider, mover with foot probes) that are sight observers ([`crate::sight::observer`]) of one
/// player standing in the room's middle, minus the same app with only the player. Homes on a grid
/// over the room's inner 30 m, so the crowd is as dense as Balmora's busiest street at 256.
fn wanderer_crowd_us(n: u16) -> (f64, f64) {
    let mut app = app(false);
    let height = MoverParams::default().height;
    app.world_mut().spawn((
        sf_ai_bevy::Perceivable { target: TARGET, chest_m: crate::sight::CHEST_RATIO * height, head_m: crate::sight::HEAD_RATIO * height },
        sf_ai_bevy::PerceivablePose { feet: home(), velocity: Vec3::ZERO },
    ));
    for _ in 0..30 {
        app.update();
    }
    let empty = us_per_tick(&mut app);
    let side = (1..=n).find(|s| s * s >= n).unwrap_or(1);
    let step = 30.0 / f32::from(side.max(2) - 1);
    for i in 0..n {
        let (x, z) = (f32::from(i % side) * step - 15.0, f32::from(i / side) * step - 15.0);
        let e = spawn_wanderer(&mut app, &nav_ws(), home().offset(Vec3::new(x, 0.0, z)), 1000 + u128::from(i), u64::from(i) + 7);
        app.world_mut().entity_mut(e).insert((AiActor(ActorKey(1000 + u128::from(i))), crate::sight::observer(height), sf_ai_bevy::AiWatchful));
    }
    // Two seconds in: corridors planned, the first walks under way, the sight stagger settled.
    for _ in 0..(2 * HZ) {
        app.update();
    }
    (empty, us_per_tick(&mut app) - empty)
}

#[test]
#[ignore = "measurement: AIM tier-2 cap sweep, AI + mover µs per tick for 32-256 wanderers seeing one player (run --release)"]
fn tier2_cap_sweep() {
    // AIM (`ai.md` "Tiers and budget"): the largest count whose AI + mover cost fits the tier's
    // main-thread budget per tick (Floor 0.55 ms, High 1.0 ms) is its tier-2 cap. Whole-app update
    // minus the player-only app; animation is not in this harness (its own `AnimBudget`).
    let mut rows = Vec::new();
    for n in SWEEP_COUNTS {
        let (empty, us) = wanderer_crowd_us(n);
        println!("AIM sweep: {n:>3} tier-2 wanderers: {:.3} ms/tick ({:.2} us/NPC; player-only app {empty:.0} us)", us / 1000.0, us / f64::from(n));
        rows.push((n, us));
    }
    for (tier, budget_us) in [("Floor", 550.0), ("High", 1000.0)] {
        let fits = rows.iter().filter(|(_, us)| *us <= budget_us).map(|(n, _)| *n).max();
        println!("AIM cap: {tier} budget {:.2} ms: largest swept count that fits = {fits:?}", budget_us / 1000.0);
    }
}

/// With nobody noticed the reactions look at nobody whole and mark nothing; somebody noticed is stepped at once, and once
/// it is over they rest again.
#[test]
fn nobody_noticed_is_not_stepped_and_nothing_of_theirs_is_marked() {
    use bevy_ecs::prelude::*;
    use sf_people_bevy::performer::WalkerBody;
    use crate::reaction::ReactionsStepped;

    let mut app = app(false);
    let walker = spawn(&mut app);
    let guard = spawn_stationary_at(&mut app, home().offset(Vec3::Z * 5.0), 0.0, 2);
    for _ in 0..HZ {
        app.update();
    }
    let stepped = |app: &App| app.world().resource::<ReactionsStepped>().0;
    let marks = |app: &App, e: Entity| {
        let e = app.world().entity(e);
        (e.get_ref::<Reaction>().unwrap().last_changed(), e.get_ref::<Searcher>().unwrap().last_changed())
    };
    let guard_body = |app: &App| app.world().entity(guard).get_ref::<WalkerBody>().unwrap().last_changed();
    let still = |app: &mut App, why: &str| {
        let before = (stepped(app), marks(app, walker), marks(app, guard), guard_body(app));
        for _ in 0..100 {
            app.update();
        }
        assert_eq!((stepped(app), marks(app, walker), marks(app, guard), guard_body(app)), before, "{why}");
    };
    still(&mut app, "nobody was ever noticed");

    raise(&mut app, guard, AwarenessBand::Curious);
    let before = stepped(&app);
    app.update();
    assert_eq!(stepped(&app), before + 1, "the guard alone");
    let reacted = (0..3 * HZ).any(|_| {
        app.update();
        app.world().get::<Reaction>(guard).unwrap().phase() == Phase::React
    });
    assert!(reacted, "the guard never reacted");
    clear(&mut app, guard);
    for _ in 0..(10 * HZ) {
        app.update();
    }
    assert_eq!(app.world().get::<Reaction>(guard).unwrap().phase(), Phase::Routine);
    still(&mut app, "it is over");
}

/// The player's body `offset` from `e`'s feet, and a talk with `e`.
fn talk_with(app: &mut App, e: bevy_ecs::entity::Entity, offset: Vec3) {
    use sf_action_bevy::ActionBody;
    let at = app.world().get::<Mover>(e).unwrap().loco.position.offset(offset);
    let body = ActionBody::new(sf_controller::Locomotion::new(at, 0.0), MoverParams::default(), WorldPos::ORIGIN);
    app.world_mut().spawn((mw_game_core::player::PlayerBody, body));
    app.world_mut().entity_mut(e).insert(sf_ai_bevy::AiPin(sf_ai::Pin::Dialogue));
}

/// BG-625: a guard on post, in `phase` of a reaction, is talked to for 10 s: he stands and faces the player. Then he goes on
/// with it and ends on his post.
fn a_talk_holds_a_guard_in(phase: Phase) {
    let mut app = app(true);
    let e = spawn_stationary(&mut app, 0.5, false);
    for _ in 0..30 {
        app.update();
    }
    let post = app.world().get::<Mover>(e).unwrap().loco.position;
    raise(&mut app, e, AwarenessBand::Searching);
    let feet = |app: &App| app.world().get::<Mover>(e).unwrap().loco.position;
    let walks = |app: &App| app.world().get::<Mover>(e).unwrap().loco.motion.velocity.with_y(0.0).length() > 0.5;
    if phase == Phase::Return {
        assert!((0..20 * HZ).any(|_| { app.update(); planar(feet(&app), post) > 3.0 }), "never went to look");
        clear(&mut app, e);
    }
    let there = |app: &App| app.world().get::<Reaction>(e).unwrap().phase() == phase && walks(app) && planar(feet(app), post) > 1.0;
    assert!((0..20 * HZ).any(|_| { app.update(); there(&app) }), "{phase:?}: never on the way");

    talk_with(&mut app, e, Vec3::Z * 1.5);
    // Two seconds to come to a stop.
    for _ in 0..2 * HZ {
        app.update();
    }
    let at = feet(&app);
    let mut farthest = 0.0_f32;
    for _ in 0..10 * HZ {
        app.update();
        farthest = farthest.max(planar(feet(&app), at));
    }
    assert!(farthest < 0.05, "{phase:?}: he walked {farthest} m in a talk");
    let yaw = app.world().get::<Mover>(e).unwrap().loco.motion.yaw;
    assert!(wrap(yaw).abs() < 0.4, "{phase:?}: he does not face the player: {yaw}");

    // The talk is over: he searches on or walks back, and is on his post in the end.
    app.world_mut().entity_mut(e).remove::<sf_ai_bevy::AiPin>();
    let searches = (0..HZ).any(|_| { app.update(); app.world().get::<Searcher>(e).unwrap().is_searching() });
    assert_eq!(searches, phase == Phase::Search, "{phase:?}: what he did goes on");
    clear(&mut app, e);
    let back = |app: &App| app.world().get::<Reaction>(e).unwrap().phase() == Phase::Routine && planar(feet(app), post) < 0.5;
    assert!((0..40 * HZ).any(|_| { app.update(); back(&app) }), "{phase:?}: he stayed {} m off his post", planar(feet(&app), post));
}

#[test]
fn a_talk_holds_a_guard_who_searches() {
    a_talk_holds_a_guard_in(Phase::Search);
}

#[test]
fn a_talk_holds_a_guard_on_the_way_back_from_a_search() {
    a_talk_holds_a_guard_in(Phase::Return);
}
