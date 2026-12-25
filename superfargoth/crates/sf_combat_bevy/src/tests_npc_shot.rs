//! Fighters that shoot (combat-delivery.md "Ranged fighters (C8e)"), headless: the harness sheet with a made-up launcher, whose
//! shots are launched here as a host would and flown by the real projectile set.

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use sf_action::{ActionClass, CharacterId, ClockTime};
use sf_action_bevy::{ActionBody, ActionCharacter, ActionSystems, ActionTick};
use sf_combat::lead::{Ballistics, LEAD_ITERS, LEAD_MIN_FRAC, SETTLE_S};
use sf_combat::npc::{BAND_MARGIN_M, NpcIntent, Tactics};
use sf_combat::projectile::{End, Impacts, Launch, ProjectileSet, ProjectileSpec, Target};
use sf_combat::sf_tunables::Def;
use sf_combat::tokens::TokenKind;
use sf_coords::WorldPos;

use crate::npc::{DuelistSteer, FighterIntent, NpcBrain, NpcEngage, NpcFightPlugin, NpcTuning, TacticsBook, TokenLedger};
use crate::npc_shot::{HoldsFire, Launcher};
use crate::tests::{DUMMY, SHEET, Sheet, app_with, spawn};
use crate::{CombatSystems, Combatant, ShotReleased};

const ARCHER: CharacterId = CharacterId(3);
const MUZZLE_M: f32 = 1.4;

/// Full after 60 ticks; the shot leaves in the loose's sixth.
pub(crate) const DRAW: &str = r#"moves: {
        "draw": (
            category: Attack, classes: [Heavy], from: [Any], rank: 50,
            slots: ["shoot.app.draw", "shoot.app.hold"], draw: (min: 0.5, full: 1.0, loose: "loose"), move_scale: 0.5, layer: Upper,
            windows: [Accept([Dodge], 0.0, End), Cancel([Dodge], 0.0, End)],
        ),
        "loose": (
            category: Attack, classes: [], slots: ["shoot.app.loose"], move_scale: 0.5, layer: Upper,
            windows: [Accept([Heavy], 0.0, End), Cancel([Heavy], 0.4, End)],
            hits: [(source: Shot, window: (0.1, End), mv: 1.0, stamina: 7.0, kind: "twang", tier: Small, stop: 0.05)],
        ),"#;

pub(crate) const TABLE: &str = r#"(
    sheet: "app_sword", skill: 1.0,
    geometry: (sweep_m: 0.0, arc_deg: 20.0),
    rows: [(move: "draw", token: Some(Ranged), band: Some((6.0, 30.0)))],
)"#;

fn arrow() -> ProjectileSpec {
    ProjectileSpec { radius: 0.02, speed: (42.0, 42.0), gravity_scale: 0.35, drag: 0.0, life_s: 5.0, owner_grace_s: 0.2, impact: Impacts::default() }
}

/// Shots as `(tick, who, strength)`, the ticks an archer's draw ran on, and what the flights ended on.
#[derive(Resource, Default)]
struct Range {
    set: ProjectileSet,
    shots: Vec<(u32, Entity, f32)>,
    ends: Vec<End>,
}

/// The host's part: a shot flies from the muzzle at the command's point.
fn host(tick: Res<ActionTick>, mut released: MessageReader<ShotReleased>, bodies: Query<(&ActionCharacter, &ActionBody, &Combatant)>, mut range: ResMut<Range>) {
    let range = &mut *range;
    let mut out = Vec::new();
    for r in released.read() {
        range.shots.push((tick.0.0, r.who, r.strength));
        let (ch, body, _) = bodies.get(r.who).unwrap();
        let from = body.loco.position.offset(Vec3::Y * MUZZLE_M);
        let (sin, cos) = ch.command.view.pitch.sin_cos();
        let (x, z) = ch.command.view.yaw.sin_cos();
        let dir = sf_combat::shot_direction(from, ch.command.aim, Vec3::new(x * cos, sin, z * cos), 1.5);
        assert!(ch.command.aim.is_some(), "it leaves aimed");
        range.set.launch(Launch { token: 0, owner: ch.id, spec: arrow(), from, vel: dir * 42.0, burst_m: 0.0 }, 64, &mut out);
    }
    let targets: Vec<Target> = bodies
        .iter()
        .map(|(ch, b, c)| {
            let feet = b.loco.position;
            Target { id: ch.id, feet, prev_feet: feet.offset(b.loco.motion.velocity / -60.0), yaw: b.loco.motion.yaw, hurt: c.fighter.hurt, evading: false }
        })
        .collect();
    range.set.step(1.0 / 60.0, &targets, |_, _, _, _| None, &mut out);
    range.ends.extend(out.iter().map(|e| e.end));
}

/// The target runs along +X.
#[derive(Resource)]
struct Runs;

pub(crate) fn range_with(moves: &str, table: &str) -> App {
    let mut app = app_with(&SHEET.replace("moves: {", moves));
    app.add_plugins(NpcFightPlugin).init_resource::<Range>();
    app.add_systems(FixedUpdate, host.in_set(CombatSystems::Apply));
    app.add_systems(
        FixedUpdate,
        (|runs: Option<Res<Runs>>, mut c: Query<&mut ActionCharacter, Without<NpcEngage>>| {
            for mut c in c.iter_mut().filter(|_| runs.is_some()) {
                c.command.stick = bevy_math::Vec2::X;
            }
        })
        .in_set(ActionSystems::Command)
        .after(crate::tests::script),
    );
    let sheet = app.world().resource::<Sheet>().0.clone();
    app.world_mut().resource_mut::<TacticsBook>().insert(&sheet, Tactics::from_ron(table).expect("the table parses"));
    spawn(&mut app, DUMMY, Vec3::ZERO, 0.0);
    app
}

pub(crate) fn archer(app: &mut App, id: u64, at: Vec3) -> Entity {
    let e = spawn(app, CharacterId(id), at, std::f32::consts::PI);
    let launcher = Launcher { flight: Ballistics::of(&arrow(), 42.0), muzzle_m: MUZZLE_M, radius: arrow().radius };
    app.world_mut().entity_mut(e).insert((NpcEngage { target: Some(DUMMY) }, DuelistSteer, launcher));
    e
}

pub(crate) fn playing(app: &App, e: Entity, mov: &str) -> bool {
    app.world().get::<ActionCharacter>(e).unwrap().state.mov == app.world().resource::<Sheet>().0.rule_key(mov)
}

fn holds(app: &App, id: CharacterId) -> bool {
    app.world().resource::<TokenLedger>().book.holds(id, DUMMY, TokenKind::Ranged)
}

pub(crate) fn off(app: &App, e: Entity) -> f32 {
    WorldPos::ORIGIN.delta_f32(app.world().get::<ActionBody>(e).unwrap().loco.position).with_y(0.0).length()
}

pub(crate) fn shots(app: &App) -> &[(u32, Entity, f32)] {
    &app.world().resource::<Range>().shots
}

fn until_shots(app: &mut App, n: usize, ticks: usize) {
    for _ in 0..ticks {
        if shots(app).len() >= n {
            return;
        }
        app.update();
    }
}

/// One shot at full strength, its token held on every tick of the draw and free after the tick it left on.
#[test]
fn it_draws_under_its_token_and_lets_go_at_full_strength() {
    let mut app = range_with(DRAW, TABLE);
    let e = archer(&mut app, 3, Vec3::Z * 15.0);
    let mut drawn = ClockTime::ZERO;
    for _ in 0..200 {
        app.update();
        if !shots(&app).is_empty() {
            break;
        }
        if playing(&app, e, "draw") {
            drawn = crate::npc_shot::played(&app.world().get::<ActionCharacter>(e).unwrap().state);
            assert!(holds(&app, ARCHER), "{drawn:?} into the draw");
        }
    }
    // 60 ticks to full, 15 of settling.
    assert_eq!(drawn, ClockTime::from_ticks(75));
    assert!(!holds(&app, ARCHER), "free on the tick the shot left");
    assert_eq!(shots(&app).iter().map(|s| (s.1, s.2)).collect::<Vec<_>>(), [(e, 1.0)]);
    for _ in 0..40 {
        app.update();
    }
    assert_eq!(app.world().resource::<Range>().ends, [End::Character(DUMMY)]);
    assert_eq!(shots(&app).len(), 1);
}

/// Skill 1 at 12 and 25 m, standing (no error) and running across: the standing one is always hit, the runner is led.
#[test]
fn it_hits_who_stands_and_leads_who_runs() {
    for z in [12.0, 25.0] {
        let mut app = range_with(DRAW, TABLE);
        archer(&mut app, 3, Vec3::Z * z);
        until_shots(&mut app, 3, 1500);
        for _ in 0..60 {
            app.update();
        }
        assert_eq!(app.world().resource::<Range>().ends, [End::Character(DUMMY); 3], "standing at {z} m");
    }
    let mut app = range_with(DRAW, TABLE);
    app.insert_resource(Runs);
    app.world_mut().resource_mut::<NpcTuning>().react.aim_per_mps_deg = 0.0;
    archer(&mut app, 3, Vec3::new(3.0, 0.0, 15.0));
    until_shots(&mut app, 1, 300);
    for _ in 0..60 {
        app.update();
    }
    assert_eq!(app.world().resource::<Range>().ends, [End::Character(DUMMY)], "a runner, without the error its speed adds");
}

#[test]
fn a_third_archer_waits_inside_its_band() {
    let mut app = range_with(DRAW, TABLE);
    let all: Vec<Entity> = [(3, -3.0), (4, 0.0), (5, 3.0)].map(|(id, x)| archer(&mut app, id, Vec3::new(x, 0.0, 15.0))).to_vec();
    let mut three_seen_waiting = false;
    for _ in 0..400 {
        app.update();
        let drawing = all.iter().filter(|e| playing(&app, **e, "draw")).count();
        assert!(drawing <= 2, "two tokens, {drawing} draws");
        three_seen_waiting |= drawing == 2;
        assert!(all.iter().all(|e| (7.0..29.0).contains(&off(&app, *e))));
    }
    assert!(three_seen_waiting && all.iter().all(|e| shots(&app).iter().any(|s| s.1 == *e)), "each in its turn: {:?}", shots(&app));
}

#[test]
fn too_near_it_backs_off_into_its_band_then_shoots() {
    let mut app = range_with(DRAW, TABLE);
    let e = archer(&mut app, 3, Vec3::Z * 2.0);
    for _ in 0..30 {
        app.update();
        assert!(!playing(&app, e, "draw"));
    }
    assert!(off(&app, e) > 2.2, "{}", off(&app, e));
    until_shots(&mut app, 1, 900);
    assert!(shots(&app).len() == 1 && off(&app, e) >= 5.9, "{}", off(&app, e));
}

/// Nothing to shoot with, or it is taken away in mid-draw: no shot, and no token kept.
#[test]
fn without_a_launcher_nobody_shoots() {
    let mut app = range_with(DRAW, TABLE);
    let e = archer(&mut app, 3, Vec3::Z * 15.0);
    let bare = archer(&mut app, 4, Vec3::new(4.0, 0.0, 15.0));
    app.world_mut().entity_mut(bare).remove::<Launcher>();
    while !playing(&app, e, "draw") {
        app.update();
    }
    for _ in 0..30 {
        app.update();
    }
    app.world_mut().entity_mut(e).remove::<Launcher>();
    for t in 0..300 {
        app.update();
        let c = &app.world().get::<ActionCharacter>(bare).unwrap().command;
        assert!(c.buttons.pressed.is_empty() && c.aim.is_none());
        assert!(t < 3 || (!playing(&app, e, "draw") && !holds(&app, ARCHER)), "tick {t}");
    }
    assert_eq!(shots(&app), []);
}

/// Told to hold its fire it starts no draw and keeps no token; a draw it has begun ends in its shot, whose tick it remembers.
#[test]
fn who_holds_its_fire_starts_no_draw_and_ends_the_one_it_began() {
    let mut app = range_with(DRAW, TABLE);
    let e = archer(&mut app, 3, Vec3::Z * 15.0);
    app.world_mut().entity_mut(e).insert(HoldsFire);
    for _ in 0..200 {
        app.update();
        assert!(!playing(&app, e, "draw") && !holds(&app, ARCHER));
    }
    app.world_mut().entity_mut(e).remove::<HoldsFire>();
    while !playing(&app, e, "draw") {
        app.update();
    }
    app.world_mut().entity_mut(e).insert(HoldsFire);
    for _ in 0..400 {
        app.update();
    }
    let left: Vec<u32> = shots(&app).iter().map(|s| s.0).collect();
    assert_eq!(left.len(), 1, "{left:?}");
    assert_eq!(app.world().get::<NpcBrain>(e).unwrap().shot_left.map(|t| t.0), Some(left[0]));
}

/// A click draw with a reload, and a row that would shoot again out of the loose: no press and no token until it is loaded.
#[test]
fn it_keeps_no_token_while_it_reloads() {
    let moves = DRAW.replace("loose: \"loose\")", "loose: \"loose\", commit: true, reload: 3.0)");
    let mut app = range_with(&moves, &TABLE.replace("band:", "chain: [(\"draw\", 1.0, false)], band:"));
    let e = archer(&mut app, 3, Vec3::Z * 15.0);
    until_shots(&mut app, 1, 300);
    while app.world().get::<Combatant>(e).unwrap().fight.reloads.first().is_some_and(|r| r.left > ClockTime::TICK) {
        assert!(!holds(&app, ARCHER) && !playing(&app, e, "draw"));
        assert!(!app.world().get::<ActionCharacter>(e).unwrap().command.buttons.pressed.contains(ActionClass::Heavy));
        app.update();
    }
    until_shots(&mut app, 2, 300);
    let s = shots(&app);
    assert!(s.len() == 2 && s[1].0 - s[0].0 > 180, "{s:?}");
}

/// Without a reload the same row shoots again out of the loose, under one token.
#[test]
fn a_chained_draw_follows_its_loose() {
    let mut app = range_with(DRAW, &TABLE.replace("band:", "chain: [(\"draw\", 1.0, false)], band:"));
    archer(&mut app, 3, Vec3::Z * 15.0);
    until_shots(&mut app, 2, 400);
    let s = shots(&app).to_vec();
    // The loose cancels 24 ticks in, 18 after its shot; then 75 of draw and 6 of loose.
    assert!(s.len() == 2 && s[1].2 >= 1.0 && s[1].0 - s[0].0 < 110, "{s:?}");
}

/// Its target dies as the shot is let go: it flies where it was aimed. During the draw it is not shot at all.
#[test]
fn a_target_that_dies_ends_a_draw_but_not_a_loose() {
    for (during, left) in [("draw", 0), ("loose", 1)] {
        let mut app = range_with(DRAW, TABLE);
        let e = archer(&mut app, 3, Vec3::Z * 15.0);
        while !playing(&app, e, during) {
            app.update();
        }
        let dummy = app.world_mut().query::<(Entity, &ActionCharacter)>().iter(app.world()).find(|(_, c)| c.id == DUMMY).unwrap().0;
        app.world_mut().get_mut::<Combatant>(dummy).unwrap().fighter.vitals.health.cur = 0.0;
        for _ in 0..150 {
            app.update();
        }
        assert_eq!(shots(&app).len(), left, "{during}");
    }
}

/// While its target draws or looses, a fighter neither guards against a blade nor takes it for a recovery.
#[test]
fn a_draw_reads_as_a_cast_and_a_loose_as_no_swing() {
    use sf_combat::npc::TargetPhase;
    let mut app = range_with(DRAW, TABLE);
    let shooter = archer(&mut app, 3, Vec3::Z * 15.0);
    let reader = spawn(&mut app, CharacterId(4), Vec3::Z * 13.8, 0.0);
    app.world_mut().entity_mut(reader).insert(NpcEngage { target: Some(ARCHER) });
    let (mut casts, mut open) = (0, 0);
    while shots(&app).len() < 2 && casts < 400 {
        app.update();
        let seen = app.world().get::<NpcBrain>(reader).unwrap().trace.at(app.world().resource::<ActionTick>().0, 0).copied();
        let Some(seen) = seen else { continue };
        assert_eq!(seen.swing, None);
        casts += usize::from(seen.view.phase == TargetPhase::Casting);
        open += usize::from(matches!(seen.view.phase, TargetPhase::Recovery { .. }));
    }
    assert!(casts >= 75 && open > 0 && playing(&app, shooter, "loose"), "{casts} {open}");
}

/// Each tunable a shooter reads changes what it does.
#[test]
fn an_override_changes_how_it_shoots() {
    let with = |def: &'static str, v: f32| {
        NpcTuning::from_values(|d: &Def<f32>| if d.name() == def { v } else { d.default_value() }, |d: &Def<u32>| if d.name() == def { 1 } else { d.default_value() })
    };
    // (tick of the first shot, its direction's sideways share, how far off the archer stands)
    let run = |tuning: NpcTuning, z: f32, skill: &str| {
        let mut app = range_with(DRAW, &TABLE.replace("skill: 1.0", skill));
        app.insert_resource(NpcTuning { react: sf_combat::npc_react::ReactTuning { aim_base_deg: 0.0, aim_per_mps_deg: 0.0, ..tuning.react }, ..tuning });
        app.insert_resource(Runs);
        let e = archer(&mut app, 3, Vec3::Z * z);
        let mut aim = f32::NAN;
        for _ in 0..200 {
            app.update();
            let c = app.world().get::<ActionCharacter>(e).unwrap();
            if playing(&app, e, "draw") && aim.is_nan() && c.state.clock.elapsed > ClockTime::from_ticks(40) {
                aim = c.command.view.yaw;
            }
        }
        (shots(&app).first().map(|s| s.0), aim)
    };
    let plain = run(NpcTuning::default(), 15.0, "skill: 0.0");
    let late = run(with(SETTLE_S.name(), 0.75), 15.0, "skill: 0.0");
    assert_eq!(late.0.unwrap() - plain.0.unwrap(), 30, "half a second more of settling");
    let led = run(with(LEAD_MIN_FRAC.name(), 1.0), 15.0, "skill: 0.0");
    assert!((led.1 - plain.1).abs() > 0.01, "{} {}", led.1, plain.1);
    let runner = sf_combat::npc_react::Seen { middle: WorldPos::ORIGIN.offset(Vec3::Z * 60.0), vel: Vec3::X * 6.0, ..Default::default() };
    let settles = |t: NpcTuning| t.lead.aim(&Ballistics::of(&arrow(), 42.0), WorldPos::ORIGIN, &runner, sf_action::Tick(0), 1.0).is_some();
    assert!(settles(NpcTuning::default()) && !settles(with(LEAD_ITERS.name(), 0.0)), "one round does not settle on a far runner");
    let near = |margin: f32| {
        let mut app = range_with(DRAW, TABLE);
        app.insert_resource(with(BAND_MARGIN_M.name(), margin));
        let e = archer(&mut app, 3, Vec3::Z * 2.0);
        for _ in 0..40 {
            app.update();
        }
        match app.world().get::<FighterIntent>(e).unwrap().0 {
            Some(NpcIntent::Close { to_m }) => to_m,
            ref other => panic!("{other:?}"),
        }
    };
    assert!((near(1.0) - 7.0).abs() < 1e-4 && (near(3.0) - 9.0).abs() < 1e-4);
}
