//! `IN1c` headless tests (`physics` feature): break debris on the fixed tick. The same break spawns
//! the same pieces with the same launch on two clients; the cap holds, the oldest fading first;
//! beyond `interact.debris.lod_m` (or without a focus) no bodies; every piece is gone after
//! `fade_s + sink_s` with its body; sanity: no NaN, nothing through the floor.

use bevy_transform::components::Transform;
use glam::Vec3;
use sf_coords::{WorldPos, WorldTransform};
use sf_ids::PlayerKey;
use sf_interaction::{BreakAction, DestructibleDef, Stage, TagId, UserKey};
use sf_physics_bevy::sf_physics::{BodyDesc, Layer, ShapeRef};
use sf_physics_bevy::{Physics, PhysicsBody, PhysicsFocus, PhysicsStreaming, PhysicsSystems};
use sf_records::RecordId;
use sf_tunables_bevy::TunablesPlugin;
use sf_world::WorldspaceId;
use smallvec::{SmallVec, smallvec};

use super::*;

const SHARDS: &str = "debris.shards";
const PIECES: usize = 4;

fn step_world(mut physics: ResMut<Physics>) {
    physics.worlds.step();
}

/// A client with one active world (a floor whose top is at y = 0), its focus at `focus`.
fn app(focus: Option<WorldPos>) -> App {
    let mut app = App::new();
    app.add_plugins((TunablesPlugin, InteractionPlugin))
        .insert_resource(Time::<Fixed>::from_hz(60.0))
        .insert_resource(PhysicsFocus(focus))
        .init_resource::<Physics>()
        .add_systems(FixedUpdate, step_world.in_set(PhysicsSystems::Step));
    // Binds the tunables (PreUpdate); no `TimePlugin`, so the fixed loop runs only when a test asks.
    app.update();
    let ws = WorldspaceId::new("test");
    let mut physics = app.world_mut().resource_mut::<Physics>();
    let floor = WorldTransform { pos: WorldPos::ORIGIN.offset(Vec3::new(0.0, -0.5, 0.0)), ..WorldTransform::IDENTITY };
    physics.insert(&ws, &BodyDesc::fixed(floor, ShapeRef::Box(Vec3::new(20.0, 0.5, 20.0)), Layer::STATIC));
    physics.worlds.set_active(Some(ws));
    let pieces: Vec<DebrisPieceDef> = (0..PIECES)
        .map(|i| {
            #[allow(clippy::cast_precision_loss)]
            let x = i as f32 * 0.12 - 0.18;
            DebrisPieceDef {
                shape: ShapeRef::Box(Vec3::splat(0.04)),
                local: Frame { translation: Vec3::new(x, 0.3, 0.0), ..Frame::default() },
                mass: 0.2,
            }
        })
        .collect();
    app.world_mut().resource_mut::<DebrisSets>().insert(RecordId::new(SHARDS), pieces);
    app
}

fn fixed(app: &mut App, runs: usize) {
    for _ in 0..runs {
        app.world_mut().run_schedule(FixedUpdate);
    }
}

/// A pot at `x` that breaks into one shard set at zero health.
fn insert_pot(app: &mut App, placement: PlacementId, x: f32) {
    app.world_mut().write_message(pot(placement, x));
    fixed(app, 1);
}

/// The index insert of a pot at `x`.
fn pot(placement: PlacementId, x: f32) -> IndexChange {
    let stage = Stage {
        at: 0.0,
        model: None,
        debris: smallvec![RecordId::new(SHARDS)],
        chunks: None,
        effect: None,
        on_break: BreakAction::None,
    };
    let def = Arc::new(InteractableDef {
        id: RecordId::new("pot"),
        slots: Vec::new(),
        verbs: SmallVec::new(),
        material: Some(TagId::of("clay")),
        destructible: Some(DestructibleDef {
            health: 10.0,
            stages: smallvec![stage],
            ignore_external: false,
            loot: None,
            salvage: smallvec![],
        }),
        carry: None,
        adverts: Vec::new(),
    });
    let object = Frame { translation: Vec3::new(x, 0.0, 0.0), ..Frame::default() };
    IndexChange::Insert { placement, def, object, owner: Entity::PLACEHOLDER, disabled: SmallVec::new() }
}

fn smash(app: &mut App, placement: PlacementId, x: f32) {
    app.world_mut().write_message(PropDamage {
        placement,
        amount: 10.0,
        kind: TagId::of("blunt"),
        point: Vec3::new(x, 0.4, 0.2),
        dir: Vec3::NEG_Z,
        culprit: Some(UserKey::Player(PlayerKey(1))),
    });
    fixed(app, 1);
}

/// A piece: (set, piece, order, fading, its body's linear velocity and position: `None` while
/// fading, BG-142).
type Piece = (RecordId, u16, u64, bool, Option<(Vec3, WorldPos)>);

/// Live pieces by spawn rank. A fading piece has no body, a simulated one is never fading.
fn pieces(app: &mut App) -> Vec<Piece> {
    let mut q = app.world_mut().query::<(&DebrisPiece, Option<&PhysicsBody>, Option<&DebrisFading>)>();
    let physics = app.world().resource::<Physics>();
    let mut out: Vec<_> = q
        .iter(app.world())
        .map(|(d, b, f)| {
            let motion = b.map(|b| {
                let w = physics.world(&b.worldspace).expect("world");
                (w.velocity(b.id).expect("body").0, w.pose(b.id).expect("body").pos)
            });
            assert_eq!(f.is_some(), motion.is_none(), "fading = out of the simulation");
            (d.set.clone(), d.piece, d.order, f.is_some(), motion)
        })
        .collect();
    out.sort_by_key(|p| p.2);
    out
}

/// A simulated piece's (velocity, position).
fn motion(p: &Piece) -> (Vec3, WorldPos) {
    p.4.expect("a simulated piece")
}

fn bodies(app: &App) -> usize {
    app.world().resource::<Physics>().worlds.body_count()
}

#[test]
fn the_same_break_spawns_the_same_pieces_and_launch_on_two_clients() {
    let run = || {
        let mut app = app(Some(WorldPos::ORIGIN));
        insert_pot(&mut app, PlacementId(7), 0.0);
        smash(&mut app, PlacementId(7), 0.0);
        pieces(&mut app)
    };
    let (a, b) = (run(), run());
    assert_eq!(a.len(), PIECES);
    let launch = |p: &[Piece]| p.iter().map(|x| (x.0.clone(), x.1, motion(x).0.to_array().map(f32::to_bits))).collect::<Vec<_>>();
    assert_eq!(launch(&a), launch(&b), "same seed, same pieces and velocities");
    for x in &a {
        let v = motion(x).0;
        assert!(v.is_finite() && v.length() > 0.1, "launched: {v}");
    }
    assert!(a.windows(2).all(|w| motion(&w[0]).0 != motion(&w[1]).0), "each piece has its own jitter");
}

#[test]
fn the_cap_holds_and_the_oldest_fade_first() {
    let mut app = app(Some(WorldPos::ORIGIN));
    app.world_mut().resource_mut::<InteractionSettings>().0.debris_awake_max = 6;
    insert_pot(&mut app, PlacementId(1), -1.0);
    insert_pot(&mut app, PlacementId(2), 1.0);
    smash(&mut app, PlacementId(1), -1.0);
    smash(&mut app, PlacementId(2), 1.0);
    fixed(&mut app, 1); // the fade inserts land
    let p = pieces(&mut app);
    assert_eq!(p.len(), 2 * PIECES, "fading pieces stay until they have sunk");
    let fading: Vec<u64> = p.iter().filter(|x| x.3).map(|x| x.2).collect();
    assert_eq!(fading, vec![0, 1], "the two oldest fade");
    for _ in 0..120 {
        fixed(&mut app, 1);
        let live = pieces(&mut app).iter().filter(|x| !x.3).count();
        assert!(live <= 6, "cap holds: {live}");
        assert_eq!(bodies(&app), 1 + live, "only simulated pieces have bodies (and the floor)");
    }
}

/// BG-142 (`IN44b`): a break every tick never holds more debris bodies than the cap; the fading
/// pieces sink outside the simulation.
#[test]
fn a_stream_of_breaks_keeps_the_bodies_within_the_cap() {
    let mut app = app(Some(WorldPos::ORIGIN));
    let cap = 6;
    app.world_mut().resource_mut::<InteractionSettings>().0.debris_awake_max = cap;
    #[allow(clippy::cast_precision_loss)]
    let at = |i: u32| (i % 10) as f32 * 0.8 - 4.0;
    for i in 0..30 {
        insert_pot(&mut app, PlacementId(u128::from(100 + i)), at(i));
    }
    let mut fading_seen = 0;
    for i in 0..30 {
        smash(&mut app, PlacementId(u128::from(100 + i)), at(i));
        let debris = bodies(&app) - 1;
        assert!(debris <= usize::from(cap), "tick {i}: {debris} debris bodies, cap {cap}");
        fading_seen = fading_seen.max(pieces(&mut app).iter().filter(|x| x.3).count());
    }
    assert!(fading_seen > 0, "the stream made pieces fade");
}

/// BG-139: a pot placed at x = 0, carried 3 m and dropped (its body now rests at x = 3) breaks
/// where it is: every piece spawns around the drop point, none at the placement.
#[test]
fn a_carried_and_dropped_object_breaks_where_its_body_is() {
    let mut app = app(Some(WorldPos::ORIGIN));
    insert_pot(&mut app, PlacementId(5), 0.0);
    let ws = WorldspaceId::new("test");
    let dropped = WorldTransform { pos: WorldPos::ORIGIN.offset(Vec3::new(3.0, 0.2, 0.0)), ..WorldTransform::IDENTITY };
    let id = app.world_mut().resource_mut::<Physics>().insert(
        &ws,
        &BodyDesc::fixed(dropped, ShapeRef::Box(Vec3::splat(0.2)), Layer::STATIC),
    );
    app.init_resource::<PhysicsStreaming>();
    app.world_mut().resource_mut::<PhysicsStreaming>().insert_placed(&ws, PlacementId(5), id);
    smash(&mut app, PlacementId(5), 3.0);
    let got = pieces(&mut app);
    assert_eq!(got.len(), PIECES);
    for p in &got {
        let at = WorldPos::ORIGIN.delta_f32(motion(p).1);
        // Spawn pose = body pose * local (x in -0.18..=0.18, y + 0.3); new bodies move next step.
        assert!((at.x - 3.0).abs() < 0.25 && (at.y - 0.5).abs() < 0.05, "piece at the drop point: {at}");
    }
}

#[test]
fn beyond_the_lod_or_without_a_focus_no_bodies() {
    for focus in [Some(WorldPos::ORIGIN.offset(Vec3::new(100.0, 0.0, 0.0))), None] {
        let mut app = app(focus);
        insert_pot(&mut app, PlacementId(3), 0.0);
        smash(&mut app, PlacementId(3), 0.0);
        assert!(pieces(&mut app).is_empty(), "{focus:?}");
        assert_eq!(bodies(&app), 1, "the floor only");
    }
}

#[test]
fn every_piece_rests_above_the_floor_and_is_gone_after_it_sank() {
    let mut app = app(Some(WorldPos::ORIGIN));
    insert_pot(&mut app, PlacementId(4), 0.0);
    smash(&mut app, PlacementId(4), 0.0);
    let s = app.world().resource::<InteractionSettings>().0;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let limit = ((s.debris_fade_s + s.debris_sink_s) * 60.0).ceil() as usize + 3;
    let mut ticks = 0;
    while !pieces(&mut app).is_empty() {
        assert!(ticks < limit, "still alive after {ticks} ticks");
        // Fading pieces have left the simulation (BG-142): they sink where they stopped.
        for (v, pos) in pieces(&mut app).iter().filter_map(|p| p.4) {
            let y = pos.to_f64().y;
            assert!(v.is_finite() && y.is_finite(), "no NaN");
            assert!(y > -0.06, "through the floor: {y}");
        }
        fixed(&mut app, 1);
        ticks += 1;
    }
    assert_eq!(bodies(&app), 1, "bodies despawned with the pieces");
}

/// BG-155: a piece keeps its size to the last tick; it goes straight down by its own height, then it is gone.
#[test]
fn a_fading_piece_keeps_its_size_and_sinks_by_its_height() {
    let mut app = app(Some(WorldPos::ORIGIN));
    insert_pot(&mut app, PlacementId(4), 0.0);
    smash(&mut app, PlacementId(4), 0.0);
    // Of each fading piece: where it began, the last place it was seen at, how deep it goes.
    let mut seen: BTreeMap<u64, (Vec3, Vec3, f32)> = BTreeMap::new();
    for _ in 0..3600 {
        let mut q = app.world_mut().query::<(&DebrisPiece, &Transform, Option<&DebrisFading>)>();
        if q.iter(app.world()).next().is_none() {
            break;
        }
        for (piece, t, fading) in q.iter(app.world()) {
            assert_eq!(t.scale, Vec3::ONE);
            let Some(f) = fading else { continue };
            let s = seen.entry(piece.order).or_insert((t.translation, t.translation, f.depth_m));
            assert!(t.translation.y <= s.1.y, "only down");
            s.1 = t.translation;
        }
        fixed(&mut app, 1);
    }
    assert_eq!((pieces(&mut app).len(), seen.len()), (0, PIECES), "all sank and are gone");
    for (from, to, depth) in seen.values() {
        let way = *from - *to;
        assert!(*depth > 0.05 && (way.y - depth).abs() < 0.1 * depth && (way.x, way.z) == (0.0, 0.0), "{way} of {depth}");
    }
}

/// `IN44` measurement: µs per fixed tick (destruction shell, debris spawn and fade, and the physics
/// step of the one active world) with 4000 pots resident, at three break rates. Run with
/// `cargo test -p sf_interaction_bevy --features physics measure_debris -- --ignored --nocapture`.
#[test]
#[ignore = "measurement: µs per fixed tick of breaks + debris + physics step: idle, a break every 0.5 s, breaks_per_tick every tick"]
#[allow(clippy::cast_precision_loss)]
fn measure_debris() {
    const POTS: u32 = 4000;
    const WARM: u32 = 60;
    const TICKS: u32 = 600;
    for (label, every, per) in [("idle", 0u32, 0u32), ("break every 30 ticks", 30, 1), ("saturated", 1, 6)] {
        let mut app = app(Some(WorldPos::ORIGIN));
        let at = |i: u32| (i % 30) as f32 - 15.0;
        for i in 0..POTS {
            app.world_mut().write_message(pot(PlacementId(u128::from(i)), at(i)));
        }
        fixed(&mut app, 1);
        let (mut next, mut sum_us, mut max_us, mut body_sum, mut body_max) = (0u32, 0.0f32, 0.0f32, 0usize, 0usize);
        for t in 0..WARM + TICKS {
            if every > 0 && t.is_multiple_of(every) {
                for _ in 0..per {
                    app.world_mut().write_message(PropDamage {
                        placement: PlacementId(u128::from(next)),
                        amount: 10.0,
                        kind: TagId::of("blunt"),
                        point: Vec3::new(at(next), 0.4, 0.2),
                        dir: Vec3::NEG_Z,
                        culprit: None,
                    });
                    next += 1;
                }
            }
            let started = std::time::Instant::now();
            app.world_mut().run_schedule(FixedUpdate);
            let us = started.elapsed().as_secs_f32() * 1e6;
            if t >= WARM {
                sum_us += us;
                max_us = max_us.max(us);
                let n = bodies(&app);
                body_sum += n;
                body_max = body_max.max(n);
            }
        }
        println!(
            "debris {label}: {:.1} us mean, {max_us:.1} us max per tick; bodies {:.1} mean, {body_max} max \
             (floor included); {next} breaks",
            sum_us / TICKS as f32,
            body_sum as f32 / TICKS as f32,
        );
    }
}
