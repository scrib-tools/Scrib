//! Enemy bars view-model (C30a, combat-hud.md "Tests"): focus by lock, swing aim and last hit with
//! its hold and fade, the damage trail, the boss bar, the poise meter, the off switch, and a duel
//! that runs the same with and without the bars.

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use sf_action::{ActionState, CharacterId, CharacterParams, MovesetKey, RuleKey, TagId, TargetId, Tick};
use sf_action_bevy::{ActionBody, ActionCharacter, ActionTick, PlayerControls};
use sf_combat::{Dealt, Defense, Fighter, GuardResult, HurtShape, Offense, PoiseSpec, Pool, Side, SwingPlan, SwingState, Tier, Vitals, WeaponShape};
use sf_controller::{Locomotion, MoverParams};
use sf_coords::WorldPos;

use crate::bars::{BossBar, CombatHudSettings, EnemyBars, EnemyBarsPlugin, EnemyBarsTuning, Taken, TargetBar};
use crate::lock::LockOn;
use crate::{CombatData, Combatant, HitLanded};

const PLAYER: CharacterId = CharacterId(1);

pub(crate) fn app() -> App {
    let mut app = App::new();
    app.add_message::<HitLanded>().init_resource::<ActionTick>().add_plugins(EnemyBarsPlugin);
    app
}

pub(crate) fn fighter(id: CharacterId, health: f32) -> Fighter {
    Fighter {
        id,
        moveset: MovesetKey::of("test"),
        vitals: Vitals { health: Pool { cur: health, max: 100.0 }, stamina: Pool::full(100.0), poise: None },
        weapon: WeaponShape { a: Vec3::ZERO, b: Vec3::Z, radius: 0.05 },
        hurt: HurtShape::from_capsule(0.3, 1.8),
        offense: Offense { attack: 10.0 },
        defense: Defense { absorb: 0.0, guard_absorb: 0.0, guard_stability: 0.0 },
        hostile: true,
        min_tier: Tier::Small,
        poise: PoiseSpec::default(),
    }
}

/// A combatant `z` metres ahead of the origin with `health` of 100.
pub(crate) fn spawn(app: &mut App, id: CharacterId, z: f32, health: f32) -> Entity {
    let character = ActionCharacter::new(id, ActionState::new(RuleKey::of("idle")), CharacterParams::default());
    let body = ActionBody::new(Locomotion::new(WorldPos::ORIGIN.offset(Vec3::Z * z), 0.0), MoverParams::default(), WorldPos::ORIGIN);
    app.world_mut().spawn((character, body, Combatant::new(fighter(id, health)))).id()
}

pub(crate) fn player(app: &mut App) -> Entity {
    let e = spawn(app, PLAYER, 0.0, 100.0);
    app.world_mut().entity_mut(e).insert(PlayerControls);
    e
}

/// One frame at gameplay tick `n`.
pub(crate) fn frame(app: &mut App, n: u32) -> EnemyBars {
    app.world_mut().resource_mut::<ActionTick>().0 = Tick(n);
    app.update();
    app.world().resource::<EnemyBars>().clone()
}

pub(crate) fn hit(app: &mut App, attacker: Entity, defender: Entity) {
    blow(app, attacker, defender, 0.0, GuardResult::default());
}

/// A blow that dealt `damage`, met by `guard`, as the fight reports it; the health it leaves is the test's.
pub(crate) fn blow(app: &mut App, attacker: Entity, defender: Entity, damage: f32, guard: GuardResult) {
    app.world_mut().write_message(HitLanded {
        attacker,
        defender,
        hit: 0,
        point: WorldPos::ORIGIN,
        kind: TagId::of("slash"),
        tier: Tier::Small,
        side: Side::default(),
        guard,
        feel: TagId::of("medium"),
        credit: Some(attacker),
        damage: Dealt::from_packet(&[(sf_combat::DamageType::default(), damage)]),
        buildup: Dealt::default(),
        push: 0.0,
        note: None,
        token: None,
        raw: 0.0,
        absorbed: 0.0,
    });
}

pub(crate) fn health(app: &mut App, e: Entity, cur: f32) {
    app.world_mut().get_mut::<Combatant>(e).unwrap().fighter.vitals.health.cur = cur;
}

fn alpha(bars: &EnemyBars) -> Option<f32> {
    bars.target.map(|t| t.alpha)
}

#[test]
fn a_lock_shows_the_target_at_full_alpha_and_unlocking_hides_it() {
    let mut app = app();
    let me = player(&mut app);
    let dummy = spawn(&mut app, CharacterId(2), 3.0, 60.0);
    app.world_mut().entity_mut(me).insert(LockOn(dummy));
    let bars = frame(&mut app, 1);
    assert_eq!(bars.target, Some(TargetBar { entity: dummy, health: 0.6, trail: 0.6, taken: None, poise: None, alpha: 1.0 }));
    // Held at full alpha while locked, long past any hold.
    assert_eq!(alpha(&frame(&mut app, 1000)), Some(1.0));
    app.world_mut().entity_mut(me).remove::<LockOn>();
    assert_eq!(frame(&mut app, 1001).target, None, "no hit yet: nothing to hold");
}

#[test]
fn first_person_swing_aim_shows_its_target_miss_included_then_holds_and_fades() {
    let mut app = app();
    let me = player(&mut app);
    let a = spawn(&mut app, CharacterId(2), 2.0, 100.0);
    let b = spawn(&mut app, CharacterId(3), 4.0, 100.0);
    let swing = SwingState { mov: RuleKey::of("light1"), start: Tick(0), plan: SwingPlan::FULL, drawn: None, landed: std::iter::empty().collect(), charged: 0, aim: Some(TargetId(2)), probes: std::iter::empty().collect() };
    app.world_mut().get_mut::<Combatant>(me).unwrap().fight.swing = Some(swing);
    for n in [0, 30, 60] {
        let bars = frame(&mut app, n);
        assert_eq!(bars.target.map(|t| (t.entity, t.alpha)), Some((a, 1.0)), "tick {n}: no hit, the aim alone");
    }
    // The swing ends at 60: held 3 s, half faded at 3.25 s, gone at 3.5 s.
    app.world_mut().get_mut::<Combatant>(me).unwrap().fight.swing = None;
    assert_eq!(alpha(&frame(&mut app, 60 + 180)), Some(1.0));
    assert_eq!(alpha(&frame(&mut app, 60 + 195)), Some(0.5));
    assert_eq!(alpha(&frame(&mut app, 60 + 210)), None);
    // A lock outranks the soft aim.
    let mut swing = app.world().get::<Combatant>(me).unwrap().fight.clone();
    swing.swing = Some(SwingState { mov: RuleKey::of("light1"), start: Tick(300), plan: SwingPlan::FULL, drawn: None, landed: std::iter::empty().collect(), charged: 0, aim: Some(TargetId(2)), probes: std::iter::empty().collect() });
    app.world_mut().get_mut::<Combatant>(me).unwrap().fight = swing;
    app.world_mut().entity_mut(me).insert(LockOn(b));
    assert_eq!(frame(&mut app, 300).target.map(|t| t.entity), Some(b));
}

#[test]
fn two_hits_in_one_frame_focus_the_later_defender() {
    let mut app = app();
    let me = player(&mut app);
    let a = spawn(&mut app, CharacterId(2), 2.0, 100.0);
    let b = spawn(&mut app, CharacterId(3), 4.0, 100.0);
    hit(&mut app, me, a);
    hit(&mut app, me, b);
    assert_eq!(frame(&mut app, 1).target.map(|t| t.entity), Some(b));
    // Someone else's hit is not the player's focus.
    hit(&mut app, a, b);
    hit(&mut app, b, a);
    assert_eq!(frame(&mut app, 2).target.map(|t| t.entity), Some(b));
}

#[test]
fn a_hit_holds_three_seconds_fades_half_a_second_and_a_new_hit_restarts_it() {
    let mut app = app();
    let me = player(&mut app);
    let dummy = spawn(&mut app, CharacterId(2), 2.0, 100.0);
    hit(&mut app, me, dummy);
    assert_eq!(alpha(&frame(&mut app, 0)), Some(1.0));
    assert_eq!(alpha(&frame(&mut app, 180)), Some(1.0));
    assert_eq!(alpha(&frame(&mut app, 195)), Some(0.5));
    assert_eq!(alpha(&frame(&mut app, 210)), None);
    // Again, with a second hit at 2 s.
    hit(&mut app, me, dummy);
    assert_eq!(alpha(&frame(&mut app, 1000)), Some(1.0));
    hit(&mut app, me, dummy);
    assert_eq!(alpha(&frame(&mut app, 1120)), Some(1.0));
    assert_eq!(alpha(&frame(&mut app, 1210)), Some(1.0), "3.5 s after the first hit, 1.5 s after the second");
    assert_eq!(alpha(&frame(&mut app, 1120 + 195)), Some(0.5));
    assert_eq!(alpha(&frame(&mut app, 1120 + 210)), None);
}

#[test]
fn a_dead_focus_reads_empty_until_its_hold_ends() {
    let mut app = app();
    let me = player(&mut app);
    let dummy = spawn(&mut app, CharacterId(2), 2.0, 100.0);
    hit(&mut app, me, dummy);
    frame(&mut app, 0);
    health(&mut app, dummy, 0.0);
    let bars = frame(&mut app, 60);
    assert_eq!(bars.target.map(|t| (t.health, t.alpha)), Some((0.0, 1.0)));
    assert_eq!(frame(&mut app, 210).target, None);
}

#[test]
fn the_trail_waits_then_falls_to_health_and_a_heal_lifts_it_at_once() {
    let mut app = app();
    let me = player(&mut app);
    let dummy = spawn(&mut app, CharacterId(2), 2.0, 100.0);
    app.world_mut().entity_mut(me).insert(LockOn(dummy));
    frame(&mut app, 0);
    health(&mut app, dummy, 60.0);
    let mut trails = Vec::new();
    for n in 1..=121 {
        let t = frame(&mut app, n).target.unwrap();
        assert!((t.health - 0.6).abs() < 1e-6);
        trails.push((n - 1, t.trail));
    }
    for (k, trail) in trails {
        // k ticks after the drop.
        let secs = f32::from(u16::try_from(k).unwrap()) / 60.0;
        let want = if secs <= 0.6 { 1.0 } else { (1.0 - 0.6 * (secs - 0.6)).max(0.6) };
        assert!((trail - want).abs() < 1e-4, "{k} ticks after the drop: trail {trail}, want {want}");
    }
    health(&mut app, dummy, 80.0);
    let t = frame(&mut app, 122).target.unwrap();
    assert!((t.trail - 0.8).abs() < 1e-6 && (t.health - 0.8).abs() < 1e-6, "{t:?}");
}

#[test]
fn the_nearer_engaged_boss_gets_the_boss_bar_and_never_the_target_bar() {
    let mut app = app();
    let me = player(&mut app);
    let near = spawn(&mut app, CharacterId(2), 5.0, 50.0);
    let far = spawn(&mut app, CharacterId(3), 10.0, 100.0);
    for (e, name) in [(near, "Near"), (far, "Far")] {
        app.world_mut().entity_mut(e).insert(BossBar { name: name.into(), engaged: true });
    }
    let bars = frame(&mut app, 1);
    let boss = bars.boss.expect("boss bar");
    assert_eq!((boss.entity, boss.name.as_str(), boss.health), (near, "Near", 0.5));
    // Locked on the boss: one readout, the boss bar.
    app.world_mut().entity_mut(me).insert(LockOn(near));
    let bars = frame(&mut app, 2);
    assert_eq!((bars.target, bars.boss.map(|b| b.entity)), (None, Some(near)));
    // Not engaged: no boss bar, and the lock shows as the target bar.
    for e in [near, far] {
        app.world_mut().get_mut::<BossBar>(e).unwrap().engaged = false;
    }
    let bars = frame(&mut app, 3);
    assert_eq!((bars.target.map(|t| t.entity), bars.boss), (Some(near), None));
    // A dead boss is no boss.
    app.world_mut().get_mut::<BossBar>(far).unwrap().engaged = true;
    health(&mut app, far, 0.0);
    assert_eq!(frame(&mut app, 4).boss, None);
}

#[test]
fn the_poise_meter_follows_its_setting_the_pool_and_a_break() {
    let mut app = app();
    let me = player(&mut app);
    let dummy = spawn(&mut app, CharacterId(2), 2.0, 100.0);
    app.world_mut().get_mut::<Combatant>(dummy).unwrap().fighter.vitals.poise = Some(Pool { cur: 30.0, max: 40.0 });
    app.world_mut().entity_mut(me).insert(LockOn(dummy));
    assert_eq!(frame(&mut app, 10).target.unwrap().poise, None, "off by default");
    app.world_mut().resource_mut::<CombatHudSettings>().poise = true;
    assert_eq!(frame(&mut app, 11).target.unwrap().poise, Some(0.25));
    app.world_mut().get_mut::<Combatant>(dummy).unwrap().fight.poise_broken_until = Some(Tick(20));
    assert_eq!(frame(&mut app, 12).target.unwrap().poise, Some(1.0));
    // Refilled after the break: the pool again.
    assert_eq!(frame(&mut app, 20).target.unwrap().poise, Some(0.25));
    // No pool: no meter.
    app.world_mut().get_mut::<Combatant>(dummy).unwrap().fighter.vitals.poise = None;
    assert_eq!(frame(&mut app, 21).target.unwrap().poise, None);
}

#[test]
fn enemy_bars_off_shows_nothing() {
    let mut app = app();
    let me = player(&mut app);
    let dummy = spawn(&mut app, CharacterId(2), 2.0, 100.0);
    app.world_mut().entity_mut(dummy).insert(BossBar { name: "Boss".into(), engaged: true });
    let other = spawn(&mut app, CharacterId(3), 3.0, 100.0);
    app.world_mut().entity_mut(me).insert(LockOn(other));
    let bars = frame(&mut app, 1);
    assert!(bars.target.is_some() && bars.boss.is_some());
    app.world_mut().resource_mut::<CombatHudSettings>().enemy_bars = false;
    assert_eq!(frame(&mut app, 2), EnemyBars::default());
}

#[test]
fn the_bars_never_feed_gameplay_a_duel_runs_the_same_with_and_without_them() {
    type Trace = Vec<(Vec<sf_combat::CombatEvent>, Vitals, Vitals)>;
    let run = |bars: bool| -> (Trace, usize) {
        let mut app = crate::tests::app();
        if bars {
            app.add_plugins(EnemyBarsPlugin);
        }
        let attacker = crate::tests::spawn(&mut app, crate::tests::ATTACKER, Vec3::ZERO, 0.0);
        let dummy = crate::tests::spawn(&mut app, crate::tests::DUMMY, Vec3::new(0.0, 0.0, 1.0), std::f32::consts::PI);
        app.world_mut().entity_mut(attacker).insert(PlayerControls);
        let (mut trace, mut shown) = (Trace::new(), 0);
        for _ in 0..240 {
            app.update();
            let vitals = |e| app.world().get::<Combatant>(e).unwrap().fighter.vitals;
            trace.push((app.world().resource::<CombatData>().events.clone(), vitals(attacker), vitals(dummy)));
            shown += usize::from(app.world().get_resource::<EnemyBars>().is_some_and(|b| b.target.is_some_and(|t| t.entity == dummy)));
        }
        (trace, shown)
    };
    let (without, _) = run(false);
    let (with, shown) = run(true);
    assert!(shown > 0, "the bars plugin showed the dummy");
    assert!(without.iter().any(|(events, ..)| !events.is_empty()), "the duel has events");
    assert_eq!(with, without);
}

fn aim_at(app: &mut App, who: Entity, target: Option<u64>) {
    let swing = target.map(|t| SwingState { mov: RuleKey::of("light1"), start: Tick(0), plan: SwingPlan::FULL, drawn: None, landed: std::iter::empty().collect(), charged: 0, aim: Some(TargetId(t)), probes: std::iter::empty().collect() });
    app.world_mut().get_mut::<Combatant>(who).unwrap().fight.swing = swing;
}

fn taken(bars: &EnemyBars) -> Option<(f32, f32, f32)> {
    bars.target.and_then(|t| t.taken).map(|Taken { from, to, light }| (from, to, light))
}

fn near(got: Option<(f32, f32, f32)>, want: (f32, f32, f32)) -> bool {
    got.is_some_and(|g| (g.0 - want.0).abs() < 1e-5 && (g.1 - want.1).abs() < 1e-5 && (g.2 - want.2).abs() < 1e-4)
}

/// The tick a blow takes health its part is lit, whole for the hold, then fading, and the trail drains only after it.
#[test]
fn a_blow_lights_what_it_took_at_its_tick_and_the_trail_waits() {
    let mut app = app();
    app.world_mut().resource_mut::<EnemyBarsTuning>().taken = sf_combat::hud::TakenTuning { enabled: true, hold_s: 0.5, fade_s: 0.5 };
    let me = player(&mut app);
    let foe = spawn(&mut app, CharacterId(2), 2.0, 80.0);
    aim_at(&mut app, me, Some(2));
    let shown = frame(&mut app, 1);
    assert!(shown.target.is_some() && taken(&shown).is_none(), "aimed at, not struck: the bar alone");
    blow(&mut app, me, foe, 30.0, GuardResult::Unguarded);
    health(&mut app, foe, 50.0);
    for (n, light) in [(10, 1.0), (40, 1.0), (55, 0.5)] {
        let bars = frame(&mut app, n);
        assert!(near(taken(&bars), (0.8, 0.5, light)), "tick {n}: {bars:?}");
        assert!((bars.target.unwrap().trail - 0.8).abs() < 1e-5, "tick {n}: the trail waits");
    }
    let bars = frame(&mut app, 80);
    assert!(taken(&bars).is_none() && (bars.target.unwrap().trail - 0.7).abs() < 1e-4, "then it drains: {bars:?}");
    // The next blow lights its own part only, what is still draining stays trail.
    blow(&mut app, me, foe, 10.0, GuardResult::Broken);
    health(&mut app, foe, 40.0);
    assert!(near(taken(&frame(&mut app, 81)), (0.5, 0.4, 1.0)));
    // Healed over: no longer taken.
    health(&mut app, foe, 100.0);
    assert!(taken(&frame(&mut app, 84)).is_none());
}

/// A miss, a blow that took nothing, a held guard with what came through it, a loss nobody struck for, a foe's own
/// blows and the switch off: the bar as before, nothing lit.
#[test]
fn nothing_is_lit_without_a_blow_that_took_health() {
    let mut app = app();
    let me = player(&mut app);
    let foe = spawn(&mut app, CharacterId(2), 2.0, 100.0);
    let other = spawn(&mut app, CharacterId(3), 3.0, 100.0);
    aim_at(&mut app, me, Some(2));
    let mut n = 0;
    let mut dark = |app: &mut App, what: &str| {
        for _ in 0..3 {
            n += 1;
            let bars = frame(app, n);
            assert!(bars.target.is_some_and(|t| t.entity == foe && t.taken.is_none()), "{what}: {bars:?}");
        }
        bars_health(app, foe)
    };
    dark(&mut app, "a miss");
    blow(&mut app, me, foe, 0.0, GuardResult::Unguarded);
    dark(&mut app, "took nothing");
    blow(&mut app, me, foe, 5.0, GuardResult::Held);
    health(&mut app, foe, 95.0);
    assert!((dark(&mut app, "guarded") - 0.95).abs() < 1e-5);
    health(&mut app, foe, 90.0);
    dark(&mut app, "poison");
    blow(&mut app, other, foe, 5.0, GuardResult::Unguarded);
    blow(&mut app, foe, me, 5.0, GuardResult::Unguarded);
    health(&mut app, foe, 85.0);
    dark(&mut app, "somebody else's blow");
    app.world_mut().resource_mut::<EnemyBarsTuning>().taken.enabled = false;
    blow(&mut app, me, foe, 5.0, GuardResult::Unguarded);
    health(&mut app, foe, 80.0);
    dark(&mut app, "switched off");
}

fn bars_health(app: &App, who: Entity) -> f32 {
    app.world().resource::<EnemyBars>().target.filter(|t| t.entity == who).unwrap().health
}

/// Struck beside the aim, or with no aim at all (a shot, a wide blow): that one's bar is up at once, its part lit, and the
/// aim has the bar back after; a lock keeps it; struck together, the one aimed at.
#[test]
fn the_struck_one_has_the_bar_while_it_is_lit() {
    let mut app = app();
    let me = player(&mut app);
    let (a, b) = (spawn(&mut app, CharacterId(2), 2.0, 100.0), spawn(&mut app, CharacterId(3), 4.0, 100.0));
    // Nobody saw its health before: from what the blow dealt.
    blow(&mut app, me, b, 25.0, GuardResult::Unguarded);
    health(&mut app, b, 75.0);
    let bars = frame(&mut app, 1);
    assert!(bars.target.is_some_and(|t| t.entity == b && (t.trail - 1.0).abs() < 1e-5) && near(taken(&bars), (1.0, 0.75, 1.0)), "{bars:?}");
    aim_at(&mut app, me, Some(2));
    let on = |app: &mut App, n| frame(app, n).target.map(|t| t.entity);
    assert_eq!((on(&mut app, 30), on(&mut app, 60)), (Some(b), Some(a)), "lit for 0.6 s, then the aim");
    for (e, left) in [(a, 90.0), (b, 60.0)] {
        blow(&mut app, me, e, 10.0, GuardResult::Unguarded);
        health(&mut app, e, left);
    }
    assert_eq!(on(&mut app, 61), Some(a), "both struck: the one aimed at");
    // One whose health is kept: the blow took nothing.
    aim_at(&mut app, me, None);
    let kept = spawn(&mut app, CharacterId(4), 4.0, 50.0);
    app.world_mut().get_mut::<Combatant>(kept).unwrap().fight.keeps_health = true;
    blow(&mut app, me, kept, 10.0, GuardResult::Unguarded);
    let bars = frame(&mut app, 200);
    assert!(bars.target.is_some_and(|t| t.entity == kept && t.taken.is_none()), "{bars:?}");
    app.world_mut().entity_mut(me).insert(LockOn(a));
    blow(&mut app, me, b, 10.0, GuardResult::Unguarded);
    health(&mut app, b, 50.0);
    assert_eq!(on(&mut app, 201), Some(a), "a lock keeps the bar");
}

/// The boss bar lights as the target bar does.
#[test]
fn a_boss_struck_lights_its_bar() {
    let mut app = app();
    let me = player(&mut app);
    let boss = spawn(&mut app, CharacterId(2), 2.0, 100.0);
    app.world_mut().entity_mut(boss).insert(BossBar { name: "Boss".into(), engaged: true });
    frame(&mut app, 1);
    blow(&mut app, me, boss, 10.0, GuardResult::Unguarded);
    health(&mut app, boss, 90.0);
    let bars = frame(&mut app, 2);
    let lit = bars.boss.unwrap().taken.unwrap();
    assert!((lit.from - 1.0).abs() < 1e-5 && (lit.to - 0.9).abs() < 1e-5 && bars.target.is_none(), "{lit:?}");
}
