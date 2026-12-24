//! From the blade's way to the broken object, with made-up weapons and an object of the shell's own.

use std::sync::Arc;

use bevy_time::{Fixed, Time};
use bevy_math::Vec3;
use mw_combat::modern::ModernParams;
use mw_interaction::breakable::{destructible_def, material};
use mw_interaction::{BreakParams, Breakable, damage_rules};
use sf_action::{CharacterId, MovesetKey, RuleKey, Tick};
use sf_combat::{Defense, Fighter, HurtShape, Offense, PoiseSpec, Pool, Tier, Vitals, WeaponShape};
use sf_coords::{WorldPos, WorldTransform};
use sf_interaction_bevy::sf_interaction::{Frame, InteractableDef};
use sf_interaction_bevy::{Destroyed, DestructionRules, Destructibles, IndexChange, InteractionPlugin};
use sf_physics_bevy::sf_physics::{BodyDesc, Layer, ShapeRef};
use sf_physics_bevy::{Physics, PhysicsStreaming};
use sf_records::{RecordDb, RecordId};
use sf_stats_bevy::sf_stats::{Inputs, StatOp};
use sf_world::{PlacementId, WorldspaceId};
use tes3::esp::{WeaponData, WeaponType};

use super::*;
use crate::bash::PLAYER_USER;

/// A class of the shipped records.
fn class(name: &str) -> Arc<mw_interaction::BreakClass> {
    let (classes, issues) = mw_interaction::BreakClasses::from_files(&[&mw_base::GAME.text("records/breakables.ron")]);
    assert!(issues.is_empty(), "{issues:?}");
    classes.get(name).cloned().expect("a shipped class")
}

const CRATE: PlacementId = PlacementId(7);

/// A fighter holding `held` before a crate of the game's own numbers.
fn yard(held: Option<&str>) -> (App, Entity) {
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).expect("kinds");
    let source = db.add_source("made_up", &[]);
    for (id, weapon_type) in [("t_maul", WeaponType::BluntTwoClose), ("t_knife", WeaponType::ShortBladeOneHand)] {
        let data = WeaponData { weapon_type, health: 100, chop_max: 12, slash_max: 12, thrust_max: 12, ..WeaponData::default() };
        db.define(source, RecordId::new(id), Weapon { id: id.into(), data, ..Weapon::default() }).expect("a weapon");
    }
    let db = Arc::new(db);
    let mut app = App::new();
    app.add_plugins((sf_tunables_bevy::TunablesPlugin, InteractionPlugin))
        .insert_resource(Time::<Fixed>::from_hz(60.0))
        .init_resource::<Physics>()
        .init_resource::<PhysicsStreaming>()
        .init_resource::<BashSettings>()
        .insert_resource(ModernRules(mw_combat::modern::ModernRules { params: ModernParams::default(), ..Default::default() }))
        .insert_resource(DefenseRecords::new(db.clone(), mw_actors::equip::EquipRules::from_db(&db), 1.0))
        .add_message::<BladeSwept>()
        .add_message::<Blow>()
        .add_systems(FixedUpdate, swings.before(BlowSystems));
    app.update();
    let mut rules = DestructionRules::default();
    damage_rules(&BreakParams::default()).into_iter().for_each(|(k, m, f)| rules.set(k, m, f));
    app.insert_resource(rules);
    let ws = WorldspaceId::new("test");
    let pose = WorldTransform { pos: WorldPos::ORIGIN.offset(Vec3::new(0.0, 0.5, 1.2)), ..WorldTransform::IDENTITY };
    let mut physics = app.world_mut().resource_mut::<Physics>();
    let body = physics.insert(&ws, &BodyDesc::fixed(pose, ShapeRef::Box(Vec3::splat(0.4)), Layer::STATIC));
    physics.worlds.set_active(Some(ws.clone()));
    physics.world_mut(&ws).expect("a world").refresh_queries();
    app.world_mut().resource_mut::<PhysicsStreaming>().insert_placed(&ws, CRATE, body);
    let id = RecordId::new("t_crate");
    let destructible = destructible_def(&id, &Breakable { class: class("crate"), spills: true }, &BreakParams::default());
    let def = InteractableDef { id, slots: Vec::new(), verbs: Default::default(), material: Some(material::WOOD), destructible, carry: None, adverts: Vec::new() };
    app.world_mut().write_message(IndexChange::Insert { placement: CRATE, def: Arc::new(def), object: Frame::default(), owner: Entity::PLACEHOLDER, disabled: Default::default() });
    app.world_mut().run_schedule(FixedUpdate);
    let fighter = Fighter {
        id: CharacterId(1),
        moveset: MovesetKey::of("t"),
        vitals: Vitals { health: Pool::full(10.0), stamina: Pool::full(10.0), poise: None },
        weapon: WeaponShape { a: Vec3::ZERO, b: Vec3::Y, radius: 0.05 },
        hurt: HurtShape::from_capsule(0.3, 1.8),
        offense: Offense { attack: 10.0 },
        defense: Defense { absorb: 0.0, guard_absorb: 0.0, guard_stability: 1.0 },
        hostile: false,
        min_tier: Tier::Small,
        poise: PoiseSpec::default(),
    };
    let user = InteractionUser { user: PLAYER_USER, actor: sf_script_bevy::PLAYER, priority: Default::default(), tags: Default::default() };
    let who = app.world_mut().spawn((Combatant::new(fighter), Wielded { weapon: held.map(RecordId::new), class: 0 }, user)).id();
    (app, who)
}

/// Swings until the crate is gone, each swing over ten ticks; how many it took.
fn swings_to_break(held: Option<&str>) -> usize {
    let (mut app, who) = yard(held);
    for n in 1..60_u32 {
        for _ in 0..10 {
            let rays = vec![(WorldPos::ORIGIN.offset(Vec3::Y * 0.5), Vec3::Z * 1.5)];
            app.world_mut().write_message(BladeSwept { attacker: who, swing: Tick(n * 30), mov: RuleKey::of("t"), hit: 0, kind: sf_action::TagId::of("chop"), mv: 1.0, strength: 1.0, rays, radius: 0.05 });
            app.world_mut().run_schedule(FixedUpdate);
        }
        if app.world().resource::<Destructibles>().get(CRATE).is_none_or(|d| d.gone) {
            let broken: Vec<_> = app.world_mut().resource_mut::<Messages<Destroyed>>().drain().collect();
            assert!(broken.len() == 1 && broken[0].0.culprit == Some(PLAYER_USER), "{broken:?}");
            return n as usize;
        }
    }
    panic!("{held:?} never breaks it");
}

#[test]
fn a_maul_takes_few_blows_a_knife_more_and_fists_most() {
    let [maul, knife, fists] = [Some("t_maul"), Some("t_knife"), None].map(swings_to_break);
    assert!(maul <= 4 && maul < knife && knife < fists, "{maul} {knife} {fists}");
}

#[test]
fn a_fighter_that_uses_nothing_is_named_by_its_sheet() {
    let (mut app, who) = yard(Some("t_maul"));
    let key = sf_rpg::ActorKey(77);
    app.world_mut().entity_mut(who).remove::<InteractionUser>().insert(CombatSheet::of(StatOwner::Actor(key)));
    let rays = vec![(WorldPos::ORIGIN.offset(Vec3::Y * 0.5), Vec3::Z * 1.5)];
    app.world_mut().write_message(BladeSwept { attacker: who, swing: Tick(1), mov: RuleKey::of("t"), hit: 0, kind: sf_action::TagId::of("chop"), mv: 1.0, strength: 1.0, rays, radius: 0.05 });
    app.world_mut().run_schedule(FixedUpdate);
    let blows: Vec<_> = app.world_mut().resource_mut::<Messages<Blow>>().drain().collect();
    assert!(blows.len() == 1 && blows[0].culprit == Some(UserKey::Actor(key)), "{blows:?}");
}

#[test]
fn strength_and_skill_count_with_a_weapon_and_without() {
    let skills = std::array::from_fn(|_| mw_stats::SkillInfo { governing: 0, specialization: 0, use_values: [1.0, 0.0, 0.0, 0.0] });
    let table = mw_stats::MwTable::with_skills(skills).expect("a table");
    let stat_rules = Arc::new(mw_stats::openmw_rules(&table, &mw_stats::MwGmst::vanilla()));
    let worth = |held: Option<&str>, skill: &str, value: f32| {
        let (mut app, who) = yard(held);
        let (owner, inputs) = (StatOwner::Actor(sf_rpg::ActorKey(78)), Inputs::default());
        let ops = ["strength", skill].map(|key| StatOp::SetBase { stat: table.table.find(key).expect("a stat"), value });
        let sheet = mw_stats::new_sheet(&table, &stat_rules, owner, &inputs, &ops).0;
        app.init_resource::<Time>()
            .add_plugins(sf_stats_bevy::SfStatsPlugin)
            .insert_resource(StatTableRes(Arc::new(table.table.clone())))
            .insert_resource(sf_stats_bevy::StatRules(stat_rules.clone()));
        app.world_mut().spawn(Stats::new(owner, sheet, inputs));
        app.world_mut().entity_mut(who).insert(CombatSheet::of(owner));
        let rays = vec![(WorldPos::ORIGIN.offset(Vec3::Y * 0.5), Vec3::Z * 1.5)];
        app.world_mut().write_message(BladeSwept { attacker: who, swing: Tick(1), mov: RuleKey::of("t"), hit: 0, kind: sf_action::TagId::of("chop"), mv: 1.0, strength: 1.0, rays, radius: 0.05 });
        app.world_mut().run_schedule(FixedUpdate);
        app.world_mut().resource_mut::<Messages<Blow>>().drain().next().expect("a blow").amount
    };
    for (held, skill) in [(None, "handtohand"), (Some("t_maul"), "bluntweapon")] {
        let [weak, strong] = [20.0, 90.0].map(|p| worth(held, skill, p));
        assert!(weak > 0.0 && strong > weak * 1.3, "{held:?}: {weak} {strong}");
    }
}
