//! Cover with nothing stood in for (docs/specs/ranged-cover.md "Tests"): sight, the combat drive, the shooting brain and its tokens
//! ([`sf_combat_bevy::npc::NpcFightPlugin`]) move bodies on the navmesh of [`crate::link_cross_tests`]. The sheet and its bow are
//! made up; a shot that leaves flies nowhere.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use glam::Vec3;
use sf_action::{BASE_RULES, CharacterId, Origin, RuleSetBuilder, SlotInfo, SlotTable};
use sf_action_bevy::{ActionBody, ActionCharacter, ActionRules, ActionTick};
use sf_ai::{CombatMethod, CoverPhase, CoverStyles, register_concern_kinds};
use sf_combat::lead::Ballistics;
use sf_combat::npc::Tactics;
use sf_combat::projectile::{Impacts, ProjectileSpec};
use sf_combat::tokens::TokenKind;
use sf_combat::CompiledSheet;
use sf_combat_bevy::npc::{NpcBrain, NpcFightPlugin, TacticsBook, TokenLedger};
use sf_combat_bevy::npc_shot::Launcher;
use sf_combat_bevy::projectile::SfProjectilePlugin;
use sf_combat_bevy::{CombatData, CombatSystems, Combatant, SfCombatPlugin, StandardCombat};
use sf_coords::WorldPos;
use sf_ids::ActorKey;
use sf_nav_bevy::NavCorridor;
use sf_records::{RecordDb, RecordFormat, apply_record_file};
use sf_tunables_bevy::{SetBy, SetTunable};

use crate::cover::{AiCover, AiCoverStyles, AiUsesCover};
use crate::link_cross_tests::{Block, Boxes, block, dead, feet, walker, yard_with};
use crate::sight_tests::{CHEST, EYE, HEAD, PLAYER};
use crate::{AiActor, AiCombat, AiConcernPlugin, AiFightsOnSight, AiObserver, AiPerceptionSystems, AiSightPlugin, AiWatchful, Perceivable};

const FOE: Vec3 = Vec3::new(11.0, 0.0, 2.0);
const FOE_ID: CharacterId = CharacterId(1);
const MUZZLE_M: f32 = 1.4;

const SHEET: &str = r#"(
    id: "yard_bow",
    rig: "test",
    weapon: (socket: "weapon", segment: ((0.0, 0.0, 0.0), (0.0, 0.0, 1.0)), radius: 0.05),
    moves: {
        "draw": (
            category: Attack, classes: [Heavy], from: [Any], rank: 50,
            slots: ["shoot.yard.draw", "shoot.yard.hold"], draw: (min: 0.5, full: 1.0, loose: "loose"), move_scale: 0.5, layer: Upper,
            windows: [Accept([Dodge], 0.0, End), Cancel([Dodge], 0.0, End)],
        ),
        "loose": (
            category: Attack, classes: [], slots: ["shoot.yard.loose"], move_scale: 0.5, layer: Upper,
            windows: [Accept([Heavy], 0.0, End), Cancel([Heavy], 0.4, End)],
            hits: [(source: Shot, window: (0.1, End), mv: 1.0, stamina: 0.0, kind: "twang", tier: Small, stop: 0.05)],
        ),
    },
)"#;

const TABLE: &str = r#"(
    sheet: "yard_bow", skill: 1.0,
    geometry: (sweep_m: 0.0, arc_deg: 20.0),
    rows: [(move: "draw", token: Some(Ranged), band: Some((5.0, 30.0)))],
)"#;

#[derive(Resource)]
struct Sheet(CompiledSheet);

/// A floor with these walls, the whole fight on it, and the foe.
fn yard(blocks: &[Block]) -> (App, Entity) {
    let mut app = yard_with(&[&[block(0.0, 0.0, 24.0, 24.0, 0.0)], blocks].concat(), &[], &[]);
    let sheet = sf_combat::load(SHEET, &|slot: &str| slot.starts_with("shoot.").then_some(1.0)).unwrap();
    let mut rules = RuleSetBuilder::new();
    rules.add_ron(&Origin::Framework, &BASE_RULES);
    sheet.add_rules(&mut rules, &Origin::Mod("test".into()));
    let base = SlotTable::new()
        .with("loco.move", SlotInfo::looping())
        .with("air.fall", SlotInfo::looping())
        .with("air.jump", SlotInfo::once(0.3))
        .with("air.land.normal", SlotInfo::once(0.25))
        .with("air.land.hard", SlotInfo::once(0.5));
    let mut data = CombatData::default();
    data.movesets.insert(sheet.clone());
    app.insert_resource(ActionRules { rules: rules.build().unwrap(), slots: Box::new(sheet.fill(base)) })
        .insert_resource(data)
        .init_resource::<StandardCombat>()
        .add_plugins((SfCombatPlugin::<StandardCombat>::default(), SfProjectilePlugin::<Boxes>::default(), NpcFightPlugin, AiSightPlugin::<Boxes>::default(), AiConcernPlugin::<Boxes>::default()))
        .configure_sets(FixedUpdate, AiPerceptionSystems::Sight.after(CombatSystems::Apply));
    app.world_mut().resource_mut::<TacticsBook>().insert(&sheet, Tactics::from_ron(TABLE).unwrap());
    app.insert_resource(Sheet(sheet));
    let mut db = RecordDb::new();
    register_concern_kinds(&mut db).unwrap();
    let source = db.add_source("test", &[]);
    let text = r#"[define(kind: "sf.ai.cover", id: "sly", value: (chance: 1.0, hidden_s: (1.0, 2.0), out_s: 5.0, leave_m: 4.0, moves: 3))]"#;
    assert!(apply_record_file(&mut db, source, text, RecordFormat::Ron).unwrap().errors.is_empty());
    app.insert_resource(AiCoverStyles(CoverStyles::from_db(&db).0));
    app.update();
    app.world_mut().write_message(SetTunable::new("ai.cover.enabled", "true", SetBy::Console));
    app.update();
    let foe = body(&mut app, FOE_ID.0, FOE, 0.0, false);
    app.world_mut().entity_mut(foe).insert(Perceivable { target: PLAYER, chest_m: CHEST, head_m: HEAD });
    (app, foe)
}

/// Somebody of this sheet who can fight.
fn body(app: &mut App, id: u64, at: Vec3, yaw: f32, hostile: bool) -> Entity {
    let e = walker(app, id, at, at);
    let (key, weapon) = (app.world().resource::<Sheet>().0.key, app.world().resource::<Sheet>().0.weapon);
    let mut fighter = dead();
    (fighter.id, fighter.moveset, fighter.weapon, fighter.hostile) = (CharacterId(id), key, weapon, hostile);
    (fighter.vitals.health, fighter.vitals.stamina) = (sf_combat::Pool::full(100.0), sf_combat::Pool::full(100.0));
    let mut e = app.world_mut().entity_mut(e);
    e.insert(Combatant::new(fighter));
    e.get_mut::<NavCorridor>().unwrap().clear_goal();
    e.get_mut::<ActionCharacter>().unwrap().state.mode.moveset = Some(key);
    e.get_mut::<ActionBody>().unwrap().teleport(WorldPos::ORIGIN.offset(at), yaw);
    e.id()
}

/// An archer that fights the foe on sight and may use cover.
fn archer(app: &mut App, id: u64, at: Vec3) -> Entity {
    let to = FOE - at;
    let e = body(app, id, at, to.x.atan2(to.z), true);
    let arrow = ProjectileSpec { radius: 0.02, speed: (42.0, 42.0), gravity_scale: 0.35, drag: 0.0, life_s: 5.0, owner_grace_s: 0.2, impact: Impacts::default() };
    let launcher = Launcher { flight: Ballistics::of(&arrow, 42.0), muzzle_m: MUZZLE_M, radius: arrow.radius };
    let style = app.world().resource::<AiCoverStyles>().0.id("sly").unwrap();
    let senses = (AiActor(ActorKey(id.into())), AiObserver { eye_m: EYE }, AiWatchful, AiFightsOnSight(PLAYER));
    app.world_mut().entity_mut(e).insert((senses, launcher, AiUsesCover(style)));
    e
}

/// One archer at the end of a tick.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Now {
    phase: Option<CoverPhase>,
    method: Option<CombatMethod>,
    draws: bool,
    token: bool,
    shot: Option<u32>,
}

fn now(app: &App, e: Entity) -> Now {
    let w = app.world();
    let c = w.get::<ActionCharacter>(e).unwrap();
    Now {
        phase: w.get::<AiCover>(e).map(AiCover::phase),
        method: w.get::<AiCombat>(e).map(|f| f.method),
        draws: c.state.mov == w.resource::<Sheet>().0.rule_key("draw"),
        token: w.resource::<TokenLedger>().book.holds(c.id, FOE_ID, TokenKind::Ranged),
        shot: w.get::<NpcBrain>(e).and_then(|b| b.shot_left).map(|t| t.0),
    }
}

/// Runs `ticks`, telling `each` archer's state after every tick, and prints what changed.
fn watch(app: &mut App, all: &[Entity], ticks: u32, mut each: impl FnMut(&App, usize, Now)) {
    let mut last = vec![None; all.len()];
    for _ in 0..ticks {
        app.update();
        for (i, &e) in all.iter().enumerate() {
            let n = now(app, e);
            if last[i].replace(n) != Some(n) {
                println!("{} #{i} {n:?} at {}", app.world().resource::<ActionTick>().0.0, feet(app, e));
            }
            each(app, i, n);
        }
    }
}

#[test]
fn the_real_brain_goes_behind_the_wall_and_shoots_from_beside_it() {
    let (mut app, _) = yard(&[block(9.0, 8.0, 11.5, 8.4, 2.5)]);
    let e = archer(&mut app, 2, Vec3::new(7.0, 0.0, 12.0));
    let (mut rounds, mut was, mut left, mut drew) = (0, None, None, false);
    watch(&mut app, &[e], 1800, |_, _, n| {
        let hides = n.phase == Some(CoverPhase::Hidden);
        if hides && was == Some(CoverPhase::Out) {
            assert!(n.shot.is_some() && n.shot != left, "it went back without its shot: {n:?}");
            rounds += 1;
        }
        if was != Some(CoverPhase::Out) && n.phase == Some(CoverPhase::Out) {
            left = n.shot;
        }
        assert!(!(hides && n.draws && !drew), "it starts no draw in its hide");
        assert!(!(hides && n.token), "nor keeps others from shooting");
        (was, drew) = (n.phase, n.draws);
    });
    assert!(rounds >= 3, "{rounds} times out and back in 30 s");
}

/// At its place it comes to rest: once there, it leaves neither its hide nor the place beside it before it means to.
#[test]
fn an_archer_stands_still_where_it_hides_and_where_it_shoots_from() {
    let (mut app, _) = yard(&[block(9.0, 8.0, 11.5, 8.4, 2.5)]);
    let e = archer(&mut app, 2, Vec3::new(7.0, 0.0, 12.0));
    let (mut was, mut there, mut stays, mut off) = (None, false, 0, 0.0_f32);
    watch(&mut app, &[e], 1800, |app, _, n| {
        if n.phase != was {
            (was, there) = (n.phase, false);
        }
        let Some(place) = app.world().get::<AiCover>(e).and_then(AiCover::place) else { return };
        let goal = match n.phase {
            Some(CoverPhase::Hidden) => place.hide,
            Some(CoverPhase::Out) => place.out,
            _ => return,
        };
        let d = feet(app, e).with_y(0.0).distance(WorldPos::ORIGIN.delta_f32(goal).with_y(0.0));
        if !there && d <= 0.2 {
            (there, stays) = (true, stays + 1);
        }
        if there {
            off = off.max(d);
        }
    });
    println!("{stays} stays, at most {off} m off");
    assert!(stays >= 4, "{stays} times at its place in 30 s");
    assert!(off <= 0.35, "{off} m away from a place it had reached");
}

/// Two walls, four archers, two tokens: each gets its turn, and no two have the same place.
#[test]
fn four_archers_share_the_walls_and_the_tokens() {
    let (mut app, _) = yard(&[block(5.0, 8.0, 7.5, 8.4, 2.5), block(14.0, 8.0, 16.5, 8.4, 2.5)]);
    let all: Vec<Entity> = [(2, 9.0), (3, 10.3), (4, 11.7), (5, 13.0)].map(|(id, x)| archer(&mut app, id, Vec3::new(x, 0.0, 12.0))).to_vec();
    let (mut shots, mut hid, mut tokens) = ([0; 4], [false; 4], [false; 4]);
    let mut last = [None; 4];
    watch(&mut app, &all, 2700, |app, i, n| {
        shots[i] += u32::from(n.shot != last[i]);
        last[i] = n.shot;
        hid[i] |= n.phase == Some(CoverPhase::Hidden);
        tokens[i] = n.token;
        if i + 1 < tokens.len() {
            return;
        }
        assert!(tokens.iter().filter(|t| **t).count() <= 2, "{tokens:?}");
        let places: Vec<_> = all.iter().filter_map(|e| app.world().get::<AiCover>(*e)?.place()).collect();
        for (k, a) in places.iter().enumerate() {
            assert!(places[..k].iter().all(|b| a.hide.delta_f32(b.hide).length() >= 1.0), "one place for two");
        }
    });
    println!("shots {shots:?}, hid {hid:?}");
    assert!(shots.iter().all(|s| *s >= 2), "each in its turn: {shots:?}");
    assert!(hid.iter().filter(|h| **h).count() >= 2, "{hid:?}");
}

/// The foe goes behind a house while the archer hides: it comes out, looks, and goes where it last saw it.
#[test]
fn a_foe_that_is_gone_is_looked_for_out_of_cover() {
    let (mut app, foe) = yard(&[block(9.0, 8.0, 11.5, 8.4, 2.5), block(1.0, 1.0, 5.0, 5.0, 3.0)]);
    let e = archer(&mut app, 2, Vec3::new(7.0, 0.0, 12.0));
    let hidden = (0..900).any(|_| {
        app.update();
        now(&app, e).phase == Some(CoverPhase::Hidden)
    });
    assert!(hidden, "{:?}", now(&app, e));
    app.world_mut().get_mut::<ActionBody>(foe).unwrap().teleport(WorldPos::ORIGIN.offset(Vec3::new(3.0, 0.0, 0.5)), 0.0);
    let (mut searched, mut left) = (false, false);
    watch(&mut app, &[e], 1500, |app, _, n| {
        searched |= n.method == Some(CombatMethod::Search);
        let placed = app.world().get::<AiCover>(e).is_some_and(|c| c.place().is_some());
        left |= searched && !placed && feet(app, e).distance(FOE) < 4.0;
    });
    assert!(searched && left, "searched {searched}, went there {left}");
}
