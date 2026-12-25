//! Cover in a yard with a wall: the bodies, the navmesh and the probe of [`crate::link_cross_tests`], a stand-in for the fight's
//! brain that puts the steer on the stick and lets a shot go when it has stood in the clear for a while.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use glam::{Vec2, Vec3};
use sf_action::{Command, Tick};
use sf_action_bevy::{ActionBody, ActionCharacter, ActionSystems, ActionTick};
use sf_ai::{CombatMethod, CombatTarget, CoverPhase, CoverStyles, register_concern_kinds};
use sf_combat::lead::Ballistics;
use sf_combat::npc::{MoveReach, Standing};
use sf_combat::projectile::{Impacts, ProjectileSpec};
use sf_combat_bevy::npc::{NpcBrain, NpcLook, NpcSteer};
use sf_combat_bevy::npc_shot::{HoldsFire, Launcher};
use sf_controller::{GroundProbe, ProbeQuery};
use sf_controller_bevy::{ControllerSystems, Dormant};
use sf_coords::WorldPos;
use sf_ids::ActorKey;
use sf_nav_bevy::NavCorridor;
use sf_records::{RecordDb, RecordFormat, apply_record_file};
use sf_tunables_bevy::{SetBy, SetTunable};

use crate::cover::{AiCover, AiCoverConfig, AiCoverDesk, AiCoverStyles, AiUsesCover};
use crate::fighter::engage_fighters;
use crate::link_cross_tests::{Block, Boxes, block, feet, walker, yard_with};
use crate::sight::AiPerceptClock;
use crate::sight_tests::{CHEST, HEAD, PLAYER};
use crate::{AiActor, AiCombat, AiCombatConfig, AiDamaged, AiFighterConfig, AiFighterSystems, Perceivable};

const MUZZLE_M: f32 = 1.4;
const FOE: Vec3 = Vec3::new(11.0, 0.0, 2.0);
const ARCHER: Vec3 = Vec3::new(8.0, 0.0, 12.0);
/// Ticks the stand-in stands in the clear before its shot leaves.
const DRAW_TICKS: u32 = 40;

#[derive(Component, Default)]
struct Draws(u32);

/// Steer on the stick; a shot after a while with a clear line, unless it holds its fire.
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)]
fn brain(tick: Res<ActionTick>, probe: Res<Boxes>, mut q: Query<(&mut ActionCharacter, &ActionBody, &mut NpcBrain, &mut Draws, Option<&NpcSteer>, Has<HoldsFire>)>) {
    for (mut c, body, mut brain, mut draws, steer, holds) in &mut q {
        c.command = Command::empty(tick.0);
        if let Some(s) = steer {
            let to = body.loco.position.delta_f32(s.to);
            c.command.stick = Vec2::new(to.x, to.z).normalize_or_zero() * s.gait;
        }
        let from = body.loco.position.offset(Vec3::Y * MUZZLE_M);
        let to = from.delta_f32(WorldPos::ORIGIN.offset(FOE + Vec3::Y));
        let clear = probe.probe_one(ProbeQuery::sphere(from, to.normalize(), to.length(), 0.02)).is_none();
        draws.0 = if holds || !clear { 0 } else { draws.0 + 1 };
        if draws.0 == DRAW_TICKS {
            (draws.0, brain.shot_left) = (0, Some(tick.0));
        }
    }
}

fn yard(blocks: &[Block], on: bool) -> App {
    let mut app = yard_with(&[&[block(0.0, 0.0, 24.0, 24.0, 0.0)], blocks].concat(), &[], &[]);
    let count = |mut clock: ResMut<AiPerceptClock>| clock.tick += 1;
    app.configure_sets(FixedUpdate, (AiFighterSystems.after(ActionSystems::Move), ControllerSystems::Drive.after(ActionSystems::Move)))
        .init_resource::<AiFighterConfig>()
        .init_resource::<AiCombatConfig>()
        .add_message::<AiDamaged>()
        .insert_resource(AiPerceptClock { tick: 0, tick_s: 1.0 / 60.0 })
        .add_systems(FixedUpdate, (brain.in_set(ActionSystems::Command), (count, engage_fighters).chain().in_set(AiFighterSystems)));
    crate::chase::add(&mut app);
    crate::cover::add::<Boxes>(&mut app);
    let mut db = RecordDb::new();
    register_concern_kinds(&mut db).unwrap();
    let source = db.add_source("test", &[]);
    let text = r#"[define(kind: "sf.ai.cover", id: "sly", value: (chance: 1.0, hidden_s: (1.0, 2.0), out_s: 4.0, leave_m: 4.0, moves: 3))]"#;
    assert!(apply_record_file(&mut db, source, text, RecordFormat::Ron).unwrap().errors.is_empty());
    app.insert_resource(AiCoverStyles(CoverStyles::from_db(&db).0));
    app.update();
    if on {
        app.world_mut().write_message(SetTunable::new("ai.cover.enabled", "true", SetBy::Console));
        app.update();
        assert!(app.world().resource::<AiCoverConfig>().enabled);
    }
    app
}

/// The foe, and an archer in a fight with it.
fn pair(app: &mut App, uses: bool) -> (Entity, Entity) {
    let foe = walker(app, 1, FOE, FOE);
    app.world_mut().entity_mut(foe).insert(Perceivable { target: PLAYER, chest_m: CHEST, head_m: HEAD });
    let e = walker(app, 2, ARCHER, ARCHER);
    app.world_mut().get_mut::<NavCorridor>(e).unwrap().clear_goal();
    let target = CombatTarget { target: PLAYER, since_tick: 0 };
    let fight = AiCombat { target, method: CombatMethod::Engage, goal: WorldPos::ORIGIN.offset(FOE), ring_m: 10.0, barked: true };
    let arrow = ProjectileSpec { radius: 0.02, speed: (42.0, 42.0), gravity_scale: 0.35, drag: 0.0, life_s: 5.0, owner_grace_s: 0.2, impact: Impacts::default() };
    let launcher = Launcher { flight: Ballistics::of(&arrow, 42.0), muzzle_m: MUZZLE_M, radius: 0.02 };
    let standing = vec![Standing { far_m: 40.0, shoots: true, reach: MoveReach::default() }];
    app.world_mut().entity_mut(e).insert((AiActor(ActorKey(2)), fight, launcher, NpcBrain { standing, ..NpcBrain::default() }, Draws::default()));
    if uses {
        let id = app.world().resource::<AiCoverStyles>().0.id("sly").unwrap();
        app.world_mut().entity_mut(e).insert(AiUsesCover(id));
    }
    (foe, e)
}

fn walls() -> [Block; 1] {
    [block(9.0, 8.0, 11.5, 8.4, 2.5)]
}

fn phase(app: &App, e: Entity) -> Option<CoverPhase> {
    app.world().get::<AiCover>(e).map(AiCover::phase)
}

/// Updates until it is in `want`, at most `most`.
fn until(app: &mut App, e: Entity, want: CoverPhase, most: u32) -> u32 {
    (0..most).find(|_| { app.update(); phase(app, e) == Some(want) }).unwrap_or_else(|| panic!("never {want:?}: {:?} at {}", phase(app, e), feet(app, e)))
}

#[test]
fn an_archer_goes_behind_a_wall_comes_out_shoots_and_goes_back() {
    let mut app = yard(&walls(), true);
    let (foe, e) = pair(&mut app, true);
    until(&mut app, e, CoverPhase::Go, 120);
    let mut looked = false;
    while phase(&app, e) == Some(CoverPhase::Go) {
        looked |= app.world().get::<NpcLook>(e).is_some();
        app.update();
    }
    assert!(looked && phase(&app, e) == Some(CoverPhase::Hidden), "it ran, {:?}", phase(&app, e));
    for _ in 0..3 {
        let before = app.world().get::<NpcBrain>(e).unwrap().shot_left;
        until(&mut app, e, CoverPhase::Out, 200);
        assert_eq!(app.world().get::<NpcBrain>(e).unwrap().shot_left, before, "no shot from behind the wall");
        assert!(app.world().get::<NpcLook>(e).is_none(), "its face to the foe");
        until(&mut app, e, CoverPhase::Hidden, 200);
        assert!(app.world().get::<NpcBrain>(e).unwrap().shot_left.is_some_and(|t: Tick| Some(t) != before), "it went back with its shot gone");
    }
    // The foe comes round the wall: it leaves, and nobody takes the place.
    let place = app.world().get::<AiCover>(e).unwrap().place().unwrap();
    let behind = place.hide.offset(Vec3::Z * 6.0);
    app.world_mut().get_mut::<ActionBody>(foe).unwrap().teleport(behind, 0.0);
    app.world_mut().get_mut::<NavCorridor>(foe).unwrap().clear_goal();
    for _ in 0..200 {
        app.update();
    }
    assert!(!app.world().get::<AiCover>(e).unwrap().place().is_some_and(|p| p.hide == place.hide));
    assert!(!app.world().resource::<AiCoverDesk>().0.book.free(ActorKey(9), place.hide, 0.5, app.world().resource::<AiPerceptClock>().tick));
}

/// It loses its foe behind the wall, as the drive tells it (`Search`, the foe where it was last seen).
#[test]
fn an_archer_that_loses_its_foe_looks_from_beside_the_wall_and_then_goes_searching() {
    let mut app = yard(&walls(), true);
    let (_, e) = pair(&mut app, true);
    until(&mut app, e, CoverPhase::Hidden, 600);
    let place = app.world().get::<AiCover>(e).unwrap().place().unwrap();
    let last_seen = WorldPos::ORIGIN.offset(FOE + Vec3::X * 2.0);
    let search = |app: &mut App, on: bool| {
        let mut fight = app.world_mut().get_mut::<AiCombat>(e).unwrap();
        (fight.method, fight.goal) = (if on { CombatMethod::Search } else { CombatMethod::Engage }, last_seen);
    };
    search(&mut app, true);
    until(&mut app, e, CoverPhase::Out, 3);
    app.update();
    assert_eq!(app.world().get::<NpcLook>(e), Some(&NpcLook(last_seen)), "it looks where it last saw it");
    // It sees it again: the same place, its face to the foe.
    search(&mut app, false);
    until(&mut app, e, CoverPhase::Hidden, 400);
    assert_eq!(app.world().get::<AiCover>(e).unwrap().place(), Some(place));
    assert!(app.world().get::<NpcLook>(e).is_none());
    // It does not: out of cover, on its way to where the foe was, and the place is anybody's.
    search(&mut app, true);
    until(&mut app, e, CoverPhase::Out, 3);
    let before = feet(&app, e).distance(FOE);
    for _ in 0..240 {
        app.update();
    }
    let w = app.world();
    assert!(w.get::<AiCover>(e).is_some_and(|c| c.place().is_none()) && w.get::<HoldsFire>(e).is_none());
    assert!(w.resource::<AiCoverDesk>().0.book.is_empty(), "nor closed");
    assert!(feet(&app, e).distance(FOE) < before - 2.0, "it searches: {} from {before}", feet(&app, e).distance(FOE));
}

/// Where it stands and what it was told, every tick.
fn walked(blocks: &[Block], on: bool, uses: bool) -> Vec<(Vec3, Option<NpcSteer>)> {
    let mut app = yard(blocks, on);
    if !on {
        app.update();
    }
    let (_, e) = pair(&mut app, uses);
    (0..600).map(|_| { app.update(); (feet(&app, e), app.world().get::<NpcSteer>(e).copied()) }).collect()
}

#[test]
fn off_without_a_row_and_without_a_wall_it_fights_as_today() {
    let today = walked(&walls(), false, false);
    assert!(today == walked(&walls(), false, true), "off");
    assert!(today == walked(&walls(), true, false), "no row");
    assert!(walked(&[], false, false) == walked(&[], true, true), "no wall");
    assert!(today != walked(&walls(), true, true), "and with all three it does something else");
}

#[test]
fn what_ends_its_cover_takes_everything_along() {
    type End = fn(&mut App, Entity);
    let ends: [End; 4] = [
        |app, e| { app.world_mut().entity_mut(e).remove::<Launcher>(); },
        |app, e| { app.world_mut().entity_mut(e).insert(Dormant); },
        |app, _| { app.world_mut().write_message(SetTunable::new("ai.cover.enabled", "false", SetBy::Console)); },
        |app, e| { app.world_mut().entity_mut(e).remove::<AiCombat>(); },
    ];
    for (i, end) in ends.into_iter().enumerate() {
        let mut app = yard(&walls(), true);
        let (_, e) = pair(&mut app, true);
        until(&mut app, e, CoverPhase::Go, 120);
        app.update();
        end(&mut app, e);
        app.update();
        app.update();
        let w = app.world();
        assert!(w.get::<AiCover>(e).is_none() && w.get::<HoldsFire>(e).is_none() && w.get::<NpcLook>(e).is_none(), "end {i}");
        assert!(w.get::<NavCorridor>(e).unwrap().goal.is_none() && w.resource::<AiCoverDesk>().0.book.is_empty(), "end {i}");
    }
}
