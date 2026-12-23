//! The NPC fight glue (combat-npc.md "Duelist (C6e)", "The C6 ↔ AI15 boundary"), headless on the crate's synthetic
//! sheet (`tests::app`): an engaged fighter turns, closes and lands on its target under a granted token, then lets the
//! token go; a fighter engaged with nobody only follows its `NpcSteer`; the duelist's sidestep is its tuning's.

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_math::{Vec2, Vec3};
use sf_action::CharacterId;
use sf_action_bevy::ActionBody;
use sf_combat::npc::{NpcIntent, Tactics};
use sf_combat::tokens::{TokenEventKind, TokenKind};
use sf_controller::MoverMode;
use sf_coords::WorldPos;

use crate::npc::{DuelistSteer, FighterIntent, NpcBrain, NpcEngage, NpcFightPlugin, NpcSteer, NpcTuning, TacticsBook, TokenLedger, TokenNote};
use crate::Combatant;
use crate::tests::{DUMMY, Log, Sheet, app, spawn};

/// The fighter's id (the harness's attacker id 1 never spawns: its script would press for it).
const NPC: CharacterId = CharacterId(3);

/// A made-up table for the harness sheet (`app_sword`): light1 from 0.8-1.1 m (the harness blade reaches a body 1 m
/// ahead), light2 as its chain, no reactions.
const TABLE: &str = r#"(
    sheet: "app_sword", skill: 1.0,
    react: (guard: (0.0, 0.0), dodge: (0.0, 0.0), parry: (0.0, 0.0), counter: (0.0, 0.0)),
    geometry: (travel_m: 0.0, sweep_m: 0.8, arc_deg: 90.0),
    rows: [
        (move: "light1", token: Some(Melee), band: Some((0.8, 1.1)), chain: [("light2", 1.0, false)]),
        (move: "light2", token: Some(Melee), chain_only: true),
    ],
)"#;

/// The harness with the fight glue and `table`.
fn fight_app(table: &str) -> App {
    let mut app = app();
    app.add_plugins(NpcFightPlugin);
    let sheet = app.world().resource::<Sheet>().0.clone();
    let tactics = Tactics::from_ron(table).expect("the table parses");
    app.world_mut().resource_mut::<TacticsBook>().insert(&sheet, tactics);
    app.init_resource::<Notes>().add_systems(Update, notes);
    app
}

#[derive(Resource, Default)]
struct Notes(Vec<TokenKindNote>);

type TokenKindNote = (CharacterId, TokenKind, TokenEventKind);

fn notes(mut read: MessageReader<TokenNote>, mut out: ResMut<Notes>) {
    out.0.extend(read.read().map(|n| (n.0.who, n.0.kind, n.0.what)));
}

fn feet(app: &App, e: Entity) -> Vec3 {
    WorldPos::ORIGIN.delta_f32(app.world().get::<ActionBody>(e).unwrap().loco.position)
}

fn intent(app: &App, e: Entity) -> Option<NpcIntent> {
    app.world().get::<FighterIntent>(e).unwrap().0.clone()
}

/// 3 m off its target, facing away: it turns, closes into its band, is granted the melee token, attacks, lands, and
/// releases the token once the swings recover; finite and on the floor throughout, no pool over its cap.
#[test]
fn an_engaged_fighter_closes_and_lands_under_its_token() {
    let mut app = fight_app(TABLE);
    let dummy = spawn(&mut app, DUMMY, Vec3::ZERO, 0.0);
    let npc = spawn(&mut app, NPC, Vec3::new(0.0, 0.0, 3.0), 0.0);
    app.world_mut().entity_mut(npc).insert((NpcEngage { target: Some(DUMMY) }, DuelistSteer));
    let mut seen = Vec::new();
    for t in 0..360 {
        app.update();
        let p = feet(&app, npc);
        assert!(p.is_finite() && p.y.abs() < 0.05, "off the floor at {t}: {p}");
        for pool in app.world().resource::<TokenLedger>().book.pools.values() {
            assert!(pool.holders.len() <= usize::from(pool.cap), "over its cap at {t}");
        }
        if let Some(i) = intent(&app, npc) {
            let kind = match i {
                NpcIntent::Close { .. } => "close",
                NpcIntent::Wait { .. } => "wait",
                NpcIntent::Attack { .. } => "attack",
                NpcIntent::Hold => "hold",
                NpcIntent::React(_) => "react",
            };
            if seen.last() != Some(&kind) {
                seen.push(kind);
            }
        }
    }
    assert_eq!(seen.first(), Some(&"close"), "it closes first: {seen:?}");
    assert!(seen.contains(&"attack"), "{seen:?}");
    let hits = &app.world().resource::<Log>().0;
    assert!(!hits.is_empty() && hits.iter().all(|h| (h.attacker, h.defender) == (npc, dummy)), "{hits:?}");
    let notes = &app.world().resource::<Notes>().0;
    let granted = notes.iter().position(|n| *n == (NPC, TokenKind::Melee, TokenEventKind::Granted)).expect("granted");
    assert!(notes[granted..].iter().any(|n| n.0 == NPC && matches!(n.2, TokenEventKind::Released(_))), "released: {notes:?}");
    let d = feet(&app, npc) - feet(&app, dummy);
    assert!(Vec2::new(d.x, d.z).length() < 2.5, "closed in: {d}");
}

/// The farthest a standing fighter swings at a standing target from (m, in steps of 0.1), and whether that swing lands: its
/// table believes in a sweep of 3 m, `blade_m` is the length of the blade in its hand.
fn swings_from(blade_m: f32, inset: Option<f32>) -> (f32, bool) {
    let table = TABLE.replace("sweep_m: 0.8", "sweep_m: 3.0").replace("band: Some((0.8, 1.1)), ", "");
    for dm in (3_u8..=30).rev() {
        let from = f32::from(dm) / 10.0;
        let mut app = fight_app(&table);
        if let Some(m) = inset {
            app.world_mut().resource_mut::<NpcTuning>().pick.reach_inset_m = m;
        }
        spawn(&mut app, DUMMY, Vec3::ZERO, 0.0);
        let npc = spawn(&mut app, NPC, Vec3::new(0.0, 0.0, from), std::f32::consts::PI);
        app.world_mut().get_mut::<Combatant>(npc).unwrap().fighter.weapon.b.z = blade_m;
        app.world_mut().entity_mut(npc).insert(NpcEngage { target: Some(DUMMY) });
        let mut swung = false;
        for _ in 0..90 {
            app.update();
            swung |= matches!(intent(&app, npc), Some(NpcIntent::Attack { .. }));
        }
        if swung {
            return (from, !app.world().resource::<Log>().0.is_empty());
        }
    }
    panic!("it never attacks with {blade_m} m of blade");
}

/// BG-454: a fighter swings from where the blade in its hand reaches, not from where its table's number says: with a blade
/// half as long it must stand that much closer, and both land. `combat.npc.pick.reach_inset_m` brings it closer still.
#[test]
fn a_fighter_comes_as_close_as_its_own_blade_needs() {
    let ((long, long_lands), (short, short_lands)) = (swings_from(1.0, None), swings_from(0.5, None));
    assert!(long_lands && short_lands, "from {long} m: {long_lands}, from {short} m: {short_lands}");
    assert!((0.35..0.65).contains(&(long - short)), "from {long} m with 1 m of blade, from {short} m with half of it");
    let (closer, _) = swings_from(1.0, Some(0.4));
    assert!(closer < long - 0.1, "inset 0.4: from {closer} m, before {long} m");
}

/// Engaged with nobody, an `NpcSteer` walks it toward its point and nothing is decided or pressed.
#[test]
fn a_fighter_engaged_with_nobody_follows_its_steer() {
    let mut app = fight_app(TABLE);
    spawn(&mut app, DUMMY, Vec3::ZERO, 0.0);
    let npc = spawn(&mut app, NPC, Vec3::new(0.0, 0.0, 3.0), 0.0);
    let to = WorldPos::ORIGIN.offset(Vec3::new(6.0, 0.0, 3.0));
    app.world_mut().entity_mut(npc).insert((NpcEngage::default(), NpcSteer { to, gait: 1.0 }));
    for _ in 0..120 {
        app.update();
        assert_eq!(intent(&app, npc), None);
    }
    let p = feet(&app, npc);
    assert!(p.x > 1.0 && (p.z - 3.0).abs() < 0.3, "walked toward +x: {p}");
    assert!(app.world().resource::<Log>().0.is_empty());
}

/// The duelist's sidestep is `NpcTuning::strafe` (`combat.npc.duelist.strafe`): with a table whose only row never
/// passes its gate it waits on the ring, and drifts sideways only with a sidestep.
#[test]
fn the_duelist_sidestep_follows_its_tuning() {
    let lateral = |strafe: f32| {
        let mut app = fight_app(&TABLE.replace("chain: [(\"light2\", 1.0, false)]", "gates: [TargetPhase(Casting)]"));
        app.world_mut().resource_mut::<NpcTuning>().strafe = strafe;
        spawn(&mut app, DUMMY, Vec3::ZERO, 0.0);
        let npc = spawn(&mut app, NPC, Vec3::new(0.0, 0.0, 2.0), 0.0);
        app.world_mut().entity_mut(npc).insert((NpcEngage { target: Some(DUMMY) }, DuelistSteer));
        for _ in 0..120 {
            app.update();
        }
        assert!(matches!(intent(&app, npc), Some(NpcIntent::Wait { .. })), "{:?}", intent(&app, npc));
        feet(&app, npc).x.abs()
    };
    let (still, side) = (lateral(0.0), lateral(0.8));
    assert!(still < 0.05 && side > 0.5, "no sidestep {still} m, sidestep {side} m");
}

/// BG-420: standing in its band with the target outside its attack arc, but not far enough off for the first person
/// rule (60 degrees), a fighter turns to it and attacks. The arc here is 40 degrees, the target 50 off.
#[test]
fn a_standing_fighter_turns_to_a_target_outside_its_arc() {
    let mut app = fight_app(&TABLE.replace("arc_deg: 90.0", "arc_deg: 40.0"));
    let dummy = spawn(&mut app, DUMMY, Vec3::ZERO, 0.0);
    // 0.95 m off (the middle of the band, so no step moves it), facing 50 degrees past the target.
    let npc = spawn(&mut app, NPC, Vec3::new(0.0, 0.0, 0.95), std::f32::consts::PI - 50_f32.to_radians());
    app.world_mut().entity_mut(npc).insert((NpcEngage { target: Some(DUMMY) }, DuelistSteer));
    for _ in 0..240 {
        app.update();
    }
    let hits = &app.world().resource::<Log>().0;
    assert!(hits.iter().any(|h| (h.attacker, h.defender) == (npc, dummy)), "it never attacked: {:?}", intent(&app, npc));
}

/// BG-428: engaged with nobody, a fighter turns on the spot to what it was told to look at behind it.
#[test]
fn a_fighter_engaged_with_nobody_turns_to_its_look() {
    let mut app = fight_app(TABLE);
    let npc = spawn(&mut app, NPC, Vec3::ZERO, 0.0);
    let at = WorldPos::ORIGIN.offset(Vec3::new(0.0, 0.0, -3.0));
    app.world_mut().entity_mut(npc).insert((NpcEngage { target: None }, crate::npc::NpcLook(at)));
    for _ in 0..240 {
        app.update();
    }
    let yaw = app.world().get::<ActionBody>(npc).unwrap().loco.motion.yaw;
    assert!(yaw.cos() < -0.9, "still {} degrees", yaw.to_degrees());
}

/// Closing in, a fighter looks where its way round leads; without a look, and at its target, it faces the target.
#[test]
fn a_fighter_that_closes_in_looks_along_its_way_and_in_reach_at_its_target() {
    let mut app = fight_app(TABLE);
    spawn(&mut app, DUMMY, Vec3::ZERO, 0.0);
    let far = Vec3::new(0.0, 0.0, 8.0);
    let npc = spawn(&mut app, NPC, far, std::f32::consts::PI);
    let look = crate::npc::NpcLook(WorldPos::ORIGIN.offset(far + Vec3::X * 50.0));
    app.world_mut().entity_mut(npc).insert((NpcEngage { target: Some(DUMMY) }, look));
    let turns = |app: &mut App, to: f32| {
        for _ in 0..120 {
            app.update();
        }
        let yaw = app.world().get::<ActionBody>(npc).unwrap().loco.motion.yaw;
        assert!((yaw - to).cos() > 0.95, "{} instead of {}", yaw.to_degrees(), to.to_degrees());
    };
    turns(&mut app, std::f32::consts::FRAC_PI_2);
    assert!(matches!(intent(&app, npc), Some(NpcIntent::Close { .. })));
    app.world_mut().entity_mut(npc).remove::<crate::npc::NpcLook>();
    turns(&mut app, std::f32::consts::PI);
    app.world_mut().get_mut::<ActionBody>(npc).unwrap().teleport(WorldPos::ORIGIN.offset(Vec3::new(0.0, 0.0, 0.95)), std::f32::consts::PI);
    app.world_mut().entity_mut(npc).insert(look);
    turns(&mut app, std::f32::consts::PI);
}

/// A fighter whose body another owner moves (over a link) lets go of its token at once, and a second one attacks.
#[test]
fn a_fighter_moved_by_another_owner_frees_its_token() {
    const SECOND: CharacterId = CharacterId(4);
    let mut app = fight_app(TABLE);
    // One attacker at a time, and no hold runs out by itself.
    let mut tuning = *app.world().resource::<NpcTuning>();
    tuning.tokens = sf_combat::tokens::TokenTuning { caps: sf_combat::tokens::TokenCaps { melee: 1, ranged: 1, charged: 1 }, hold_max_s: 1e3, ..tuning.tokens };
    app.insert_resource(tuning);
    spawn(&mut app, DUMMY, Vec3::ZERO, 0.0);
    let first = spawn(&mut app, NPC, Vec3::new(0.0, 0.0, 0.95), std::f32::consts::PI);
    let second = spawn(&mut app, SECOND, Vec3::new(0.0, 0.0, -0.95), 0.0);
    app.world_mut().entity_mut(first).insert(NpcEngage { target: Some(DUMMY) });
    let holds = |app: &App, who| app.world().resource::<TokenLedger>().book.holds(who, DUMMY, TokenKind::Melee);
    assert!((0..60).any(|_| {
        app.update();
        holds(&app, NPC)
    }));
    app.world_mut().entity_mut(first).insert(sf_action_bevy::Operated);
    app.world_mut().entity_mut(second).insert(NpcEngage { target: Some(DUMMY) });
    app.update();
    assert!(!holds(&app, NPC) && intent(&app, first).is_none());
    assert!((0..60).any(|_| {
        app.update();
        holds(&app, SECOND)
    }));
}

/// Heights are the bodies' own: whether a fighter in reach seen from above swings goes by how tall both really are and how
/// high each stands or hovers.
#[test]
fn a_fighter_swings_at_a_target_its_body_is_level_with() {
    // Who hovers how high and how tall each is: the fighter, its target.
    let swings = |npc_at: (f32, f32), dummy_at: (f32, f32)| {
        let mut app = fight_app(TABLE);
        let mut spawned = |id, (up, tall): (f32, f32), z, yaw| {
            let e = spawn(&mut app, id, Vec3::new(0.0, up, z), yaw);
            let mut body = app.world_mut().get_mut::<ActionBody>(e).unwrap();
            body.params.height = tall;
            if up > 0.0 {
                body.loco.mode = MoverMode::Fly { hover: Some(up) };
            }
            e
        };
        spawned(DUMMY, dummy_at, 0.0, 0.0);
        let npc = spawned(NPC, npc_at, 0.95, std::f32::consts::PI);
        app.world_mut().entity_mut(npc).insert(NpcEngage { target: Some(DUMMY) });
        let swung = (0..60).any(|_| {
            app.update();
            matches!(intent(&app, npc), Some(NpcIntent::Attack { .. }))
        });
        let reach_m = app.world().get::<NpcBrain>(npc).unwrap().reach_m;
        assert!((0.8..=1.1).contains(&reach_m), "{reach_m}: inside its only opener's band");
        swung
    };
    assert!(swings((1.5, 1.2), (0.0, 1.8)), "hovering over one on the ground");
    assert!(swings((0.0, 1.8), (1.3, 1.8)) && swings((1.3, 1.8), (0.0, 1.8)), "one of them on a crate");
    assert!(!swings((0.0, 1.8), (2.5, 1.8)) && !swings((2.5, 1.8), (0.0, 1.8)), "a storey apart");
    assert!(swings((0.0, 3.0), (2.5, 1.8)), "a giant");
}
