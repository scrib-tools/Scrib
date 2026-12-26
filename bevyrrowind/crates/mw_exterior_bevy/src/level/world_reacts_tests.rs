//! CB-REACTS is reachable (scene `level-world-reacts`): the shipped records, level, panel and switches, the player's own casts. No
//! install: people and the sword are records made up under the level's ids. The weather that rains: `weather_pick_tests.rs`.

use bevy::prelude::*;
use mw_environment_bevy::swim::InWater;
use mw_game_core::player::{HOST_KEY, PlayerAvatar, PlayerBody};
use mw_player_bevy::PLAYER_CHARACTER;
use mw_player_bevy::dummy::{self, Sparring, TrainingDummy};
use mw_player_bevy::vitals::CombatSheet;
use mw_rpg_bevy::cast::readied::PickSpell;
use mw_rpg_bevy::effects::test_records::{NPC, words_db};
use sf_action::{ActionState, CharacterParams, RuleKey, ViewDir};
use sf_action_bevy::{ActionBody, ActionCharacter};
use sf_ai::{DirectiveKind, DirectiveSource, DirectiveSpec, DirectiveStack, GameTime, ModernPolicy};
use sf_ai_bevy::AiDirectives;
use sf_character_bevy::Character;
use sf_combat_bevy::{CastCue, CastMoment};
use sf_controller::{Locomotion, MoverParams};
use sf_coords::WorldPos;
use sf_effects_bevy::sf_effects::{Tag, WorldRules};
use sf_effects_bevy::{EffectIndex, Effects, SourceTableRes};
use sf_fx_bevy::sf_fx::{FxSource, StandingFx};
use sf_records::RecordId;
use sf_reactions_bevy::{Carrying, Patch, Rain, Reacts, StartOver, WorldRulesRes};
use sf_scenekit_bevy::{ActiveKit, KitActions, press};
use sf_stats_bevy::sf_stats::{ActorKey, Role, StatOwner};
use sf_stats_bevy::{StatTableRes, Stats};
use sf_tunables_bevy::{SetBy, SetTunable, Tunables};
use tes3::esp::WeaponType;

const PLAYER: StatOwner = StatOwner::Player(HOST_KEY);
/// From a strike to all of it told: the bolt's way over the level and what comes after, ticks.
const FLIGHT: usize = 90;

struct Yard {
    app: App,
    player: Entity,
    dummy: Entity,
    comer: Entity,
}

/// The level as the scene opens it, with the scene's own switches.
fn yard() -> Yard {
    let level = crate::level::find("world-reacts").expect("the level loads").1;
    let sword = level.player_held.iter().map(|id| (id.as_str(), WeaponType::LongBladeOneHand));
    let db = super::archery_tests::records_over(words_db(&[&mw_base::GAME.text("records/world_reacts.ron")]), sword);
    let mut app = super::archery_tests::game_with(&level, db.clone(), |app| {
        mw_rpg_bevy::stats::add(app, Some(db));
        dummy::add(app);
        crate::reacts::add(app);
        let kit = crate::level::kit::find("world-reacts").unwrap().unwrap();
        let weathers = super::weather_pick::of_kit(&kit).expect("a weather row");
        assert_eq!(weathers.iter().map(|w| w.0.as_str()).collect::<Vec<_>>(), ["Clear", "Rain"]);
        super::weather_pick::add(app, &crate::level::worldspace("world-reacts"), weathers);
    });
    app.add_systems(Update, super::equip_player);
    let at = WorldPos::from_f64(level.spawn("start").expect("a start").at.as_dvec3());
    let yaw = std::f32::consts::PI;
    let who = ActionCharacter::new(PLAYER_CHARACTER, ActionState::new(RuleKey::of("loco")), CharacterParams::default());
    let stand = ActionBody::new(Locomotion::new(at, yaw), MoverParams::default(), WorldPos::ORIGIN);
    let player = app.world_mut().spawn((PlayerBody, who, stand, Transform::IDENTITY)).id();
    app.world_mut().spawn((PlayerAvatar, Character::record("NPC_", RecordId::new("player")), ChildOf(player)));
    super::archery_tests::open(&mut app, &level);
    let world = app.world_mut();
    let comer = world.query_filtered::<Entity, With<Sparring>>().single(world).expect("one who comes");
    let dummy = world.query_filtered::<Entity, (With<TrainingDummy>, Without<Sparring>)>().single(world).expect("one who stands");
    for body in [dummy, comer] {
        // The dressed record is the install's.
        let avatar = world.get::<Children>(body).unwrap()[0];
        world.entity_mut(avatar).insert(Character::record("NPC_", RecordId::new(NPC)));
    }
    let scenes = mw_base::GAME.text("scenes.ron");
    let scene = scenes.split("name: \"level-world-reacts\"").nth(1).expect("the scene").split("name: \"").next().unwrap();
    let sets: Vec<(&str, &str)> = scene.split('"').filter_map(|s| s.split_once('=')).collect();
    assert_eq!(sets.len(), 6);
    for (id, value) in sets {
        world.write_message(SetTunable::new(id, value.to_owned(), SetBy::Console));
    }
    let mut yard = Yard { app, player, dummy, comer };
    yard.ticks(60);
    yard
}

impl Yard {
    fn ticks(&mut self, n: usize) {
        (0..n).for_each(|_| self.app.update());
    }

    fn seconds(&mut self, s: usize) {
        self.ticks(s * 60);
    }

    fn named(&mut self, name: &str) -> Entity {
        let world = self.app.world_mut();
        world.query::<(Entity, &Name, &Reacts)>().iter(world).find(|(_, n, _)| n.as_str() == name).map_or_else(|| panic!("no carrier {name}"), |(e, ..)| e)
    }

    /// `who` is in the state.
    fn is(&self, who: Entity, state: &str) -> bool {
        let world = self.app.world();
        world.resource::<WorldRulesRes>().0.has(world.get::<Carrying>(who).expect("a carrier").states(), &Tag::new(state))
    }

    fn crate_is(&mut self, n: usize, state: &str) -> bool {
        let e = self.named(&format!("crate-{n}"));
        self.is(e, state)
    }

    fn health(&self, body: Entity) -> f32 {
        let world = self.app.world();
        let table = &world.resource::<StatTableRes>().0;
        let owner = world.get::<CombatSheet>(body).expect("has a sheet").owner;
        world.get::<Stats>(world.resource::<EffectIndex>().get(owner).unwrap()).unwrap().view(table).current(table.role(Role::Health).unwrap())
    }

    fn at(&self, body: Entity) -> WorldPos {
        self.app.world().get::<ActionBody>(body).unwrap().loco.position
    }

    fn put(&mut self, body: Entity, x: f32, z: f32) {
        self.app.world_mut().get_mut::<ActionBody>(body).unwrap().loco.position = WorldPos::from_f64(Vec3::new(x, 0.0, z).as_dvec3());
    }

    /// The player looks at the place and casts from full magicka.
    fn cast(&mut self, spell: &str, at: Vec3) {
        press(self.app.world_mut(), "fill", None).unwrap();
        let to = self.at(self.player).offset(Vec3::Y * 1.5).delta_f32(WorldPos::from_f64(at.as_dvec3()));
        self.app.world_mut().get_mut::<ActionCharacter>(self.player).unwrap().command.view = ViewDir { yaw: to.x.atan2(to.z), pitch: to.y.atan2(to.x.hypot(to.z)) };
        self.app.world_mut().write_message(PickSpell(RecordId::new(spell)));
        self.ticks(3);
        self.app.world_mut().write_message(CastCue { who: self.player, at: CastMoment::Start });
        self.ticks(FLIGHT);
    }

    fn cast_at_crate(&mut self, spell: &str, n: usize) {
        let e = self.named(&format!("crate-{n}"));
        let at = self.app.world().get::<GlobalTransform>(e).map(GlobalTransform::translation).filter(|t| *t != Vec3::ZERO);
        let place = at.unwrap_or_else(|| self.app.world().get::<Transform>(e).unwrap().translation);
        self.cast(spell, Vec3::new(place.x, 0.5, place.z));
    }

    fn cast_at_body(&mut self, spell: &str, body: Entity) {
        let at = self.at(body).offset(Vec3::Y).to_f64().as_vec3();
        self.cast(spell, at);
    }

    fn patches(&mut self) -> usize {
        let world = self.app.world_mut();
        world.query::<&Patch>().iter(world).count()
    }
}

/// Every record is read, the player knows the three bolts, and every row of the panel is bound.
#[test]
fn the_scene_has_its_bolts_rules_and_panel() {
    let yard = yard();
    let world = yard.app.world();
    let text = mw_base::GAME.text("records/world_reacts.ron");
    let states: Vec<&str> = text.split("define(").skip(1).filter(|d| d.contains("sf.effects.state")).map(|d| d.split("id: \"").nth(1).unwrap().split('"').next().unwrap()).collect();
    let rules = &world.resource::<WorldRulesRes>().0;
    let own: Vec<String> = (0..states.len()).map(|i| rules.state_id(i).to_string()).collect();
    assert!(states.iter().all(|s| own.contains(&(*s).to_owned())), "{states:?} are not all of {own:?}");
    let db = words_db(&[&text]);
    let (_, issues) = WorldRules::build(&db, |spell| world.resource::<SourceTableRes>().0.get(spell).is_some());
    assert!(issues.is_empty(), "{issues:?}");
    let level = crate::level::find("world-reacts").unwrap().1;
    let book = &world.get::<Effects>(world.resource::<EffectIndex>().get(PLAYER).unwrap()).unwrap().book;
    for spell in &level.player_known {
        assert!(book.knows(&RecordId::new(spell)) && world.resource::<SourceTableRes>().0.get(&RecordId::new(spell)).is_some(), "{spell}");
    }
    let (kit, tunables, actions) = (&world.resource::<ActiveKit>().kit, world.resource::<Tunables>(), world.resource::<KitActions>());
    kit.check_bindings(|t| tunables.id(t).is_some(), |a| actions.has(a)).expect("every row is bound");
}

/// A fire bolt on the lawn: the fire goes over it, not past its edge; plants would be gone where it burnt; a body in it catches fire.
#[test]
fn fire_goes_over_the_lawn_and_whoever_stands_in_it_burns() {
    use sf_reactions_bevy::TurfCell;
    let mut yard = yard();
    yard.app.init_resource::<sf_groundcover_bevy::Cleared>();
    let dummy = yard.dummy;
    yard.put(dummy, 4.0, -9.0);
    // Past the crates, on the near side of the lawn.
    let player = yard.player;
    yard.put(player, -4.0, -4.0);
    yard.cast("ember_dart", Vec3::new(-4.0, 0.0, -7.5));
    let cells = |yard: &mut Yard| {
        let world = yard.app.world_mut();
        world.query::<&TurfCell>().iter(world).map(|c| c.0).collect::<Vec<_>>()
    };
    assert!(!cells(&mut yard).is_empty(), "it caught");
    let mut burnt = false;
    for _ in 0..20 {
        yard.seconds(1);
        burnt |= yard.is(dummy, "state.burning");
    }
    assert!(burnt, "the fire reached the dummy");
    let all = cells(&mut yard);
    assert!(all.iter().all(|(x, z)| (-4..4).contains(x) && (-9..-3).contains(z)), "only on the lawn: {all:?}");
    assert!(all.len() > 30, "{}", all.len());
    assert_eq!(yard.app.world().resource::<sf_groundcover_bevy::Cleared>().squares.len(), all.len(), "all of it is scorched by now");
    assert!((1..=6).all(|n| !yard.crate_is(n, "state.burning")), "the crates stand too far off");
    press(yard.app.world_mut(), "over", None).unwrap();
    yard.ticks(3);
    assert!(cells(&mut yard).is_empty() && yard.app.world().resource::<sf_groundcover_bevy::Cleared>().squares.is_empty());
}

/// Fire lights a crate and goes on to its neighbour; water puts the neighbour out and it stays so beside the fire; the rest burns out.
#[test]
fn fire_goes_along_the_row_and_water_stops_it() {
    let mut yard = yard();
    yard.cast_at_crate("ember_dart", 3);
    assert!(yard.crate_is(3, "state.burning"));
    assert!(!yard.crate_is(4, "state.burning"), "not at once");
    yard.seconds(5);
    assert!(yard.crate_is(4, "state.burning") && yard.crate_is(2, "state.burning"), "the next ones catch");
    yard.cast_at_crate("water_dart", 4);
    assert!(!yard.crate_is(4, "state.burning") && yard.crate_is(4, "state.wet"));
    yard.seconds(18);
    assert!((1..=3).all(|n| yard.crate_is(n, "state.burnt")), "they burnt out");
    assert!((4..=6).all(|n| !yard.crate_is(n, "state.burning") && !yard.crate_is(n, "state.burnt")), "the wet one stopped it");
    press(yard.app.world_mut(), "over", None).expect("the button runs");
    yard.ticks(3);
    assert!((1..=6).all(|n| !yard.crate_is(n, "state")), "as at the start");
    // Stone does not burn, but gets wet.
    let stone = yard.named("stone");
    yard.cast("ember_dart", Vec3::new(5.25, 0.5, -2.0));
    assert!(!yard.is(stone, "state"));
    yard.cast("water_dart", Vec3::new(5.25, 0.5, -2.0));
    assert!(yard.is(stone, "state.wet"));
}

/// How fast the player still goes who ran at 2 m/s over (0, 3) and let go half a second ago.
fn glide(yard: &mut Yard) -> f32 {
    yard.put(yard.player, 0.0, 3.0);
    yard.ticks(2);
    yard.app.world_mut().get_mut::<ActionBody>(yard.player).unwrap().loco.motion.velocity = Vec3::X * 2.0;
    yard.ticks(30);
    yard.app.world().get::<ActionBody>(yard.player).unwrap().loco.motion.velocity.length()
}

/// Frost on the floor makes a patch where feet glide on; frost on somebody makes them slow for a while.
#[test]
fn frost_makes_ice_and_slow_bodies() {
    let mut yard = yard();
    let ground = glide(&mut yard);
    yard.put(yard.player, 0.0, 6.0);
    yard.cast("frost_dart", Vec3::new(0.0, 0.0, 3.0));
    assert_eq!(yard.patches(), 1);
    let ice = glide(&mut yard);
    assert!(ice > 2.0 * ground, "{ice} m/s on ice, {ground} m/s on the floor");
    yard.put(yard.player, 0.0, 6.0);

    let comer = yard.comer;
    let pace = |yard: &Yard| yard.app.world().get::<ActionBody>(comer).unwrap().params.pace;
    yard.cast_at_body("frost_dart", comer);
    assert!(yard.is(comer, "state.chilled") && pace(&yard) < 1.0, "slow: {}", pace(&yard));
    yard.seconds(7);
    assert!((pace(&yard) - 1.0).abs() < 1e-6, "and well again");
}

/// Fire burns a dummy on after the strike; in the puddle it stops. Whoever stands beside a burning crate burns too.
#[test]
fn a_body_burns_until_it_stands_in_the_puddle() {
    let mut yard = yard();
    let dummy = yard.dummy;
    yard.cast_at_body("ember_dart", dummy);
    assert!(yard.is(dummy, "state.burning.body"));
    let struck = yard.health(dummy);
    yard.seconds(2);
    let burnt = yard.health(dummy);
    assert!(burnt < struck, "it burns on: {struck} to {burnt}");
    yard.put(dummy, 3.5, 2.0);
    yard.seconds(1);
    assert!(!yard.is(dummy, "state.burning") && yard.is(dummy, "state.wet"));
    let out = yard.health(dummy);
    yard.seconds(3);
    assert!(yard.health(dummy) >= out, "nothing hurts it any more");

    yard.cast_at_crate("ember_dart", 3);
    yard.put(yard.player, -0.75, -1.0);
    yard.seconds(5);
    assert!(yard.is(yard.player, "state.burning.body"));
    yard.put(yard.player, 3.5, 2.0);
    yard.seconds(1);
    assert!(!yard.is(yard.player, "state.burning"));
}

/// Fire asks for no side (owner 2026-12-25: "Fire can burn us and our friends"): who follows the player burns from the player's own
/// bolt, and from a crate the player lit.
#[test]
fn a_friend_burns_too() {
    let mut yard = yard();
    let friend = yard.dummy;
    let StatOwner::Actor(key) = yard.app.world().get::<CombatSheet>(friend).unwrap().owner else { panic!("the dummy is an actor") };
    let mut stack = DirectiveStack::new(key, GameTime::default());
    let follow = DirectiveKind::Follow(ActorKey::player(HOST_KEY));
    stack.push(DirectiveSpec::new(follow, DirectiveSource::Script), GameTime::default(), &ModernPolicy, &mut Vec::new());
    yard.app.world_mut().get_resource_or_init::<AiDirectives>().insert(stack);

    let whole = yard.health(friend);
    yard.cast_at_body("ember_dart", friend);
    assert!(yard.is(friend, "state.burning.body"));
    yard.seconds(2);
    assert!(yard.health(friend) < whole, "it hurts");
    yard.put(friend, 3.5, 2.0);
    yard.seconds(1);
    assert!(!yard.is(friend, "state.burning"));

    // Out of the puddle first: who is wet does not catch.
    yard.put(friend, -7.5, 0.0);
    yard.ticks(3);
    yard.app.world_mut().write_message(StartOver);
    yard.ticks(3);
    assert!(!yard.is(friend, "state.wet"));
    yard.cast_at_crate("ember_dart", 3);
    yard.put(friend, -0.75, -1.0);
    yard.seconds(5);
    assert!(yard.is(friend, "state.burning.body"), "from the crate");
}

/// Whoever goes into a lake or the sea is no longer on fire (the level has none: the swim rule's answer is made up).
#[test]
fn deep_water_puts_a_body_out() {
    let mut yard = yard();
    let dummy = yard.dummy;
    yard.cast_at_body("ember_dart", dummy);
    assert!(yard.is(dummy, "state.burning.body"));
    yard.app.insert_resource(InWater([dummy].into_iter().collect()));
    yard.ticks(3);
    assert!(!yard.is(dummy, "state.burning") && yard.is(dummy, "state.wet"));
}

/// Rain puts the fire out and wets the row, without drips.
#[test]
fn rain_puts_it_out() {
    let mut yard = yard();
    yard.cast_at_crate("ember_dart", 3);
    assert!(yard.crate_is(3, "state.burning"));
    yard.app.insert_resource(Rain(1.0));
    yard.seconds(2);
    assert!(!yard.crate_is(3, "state.burning") && (1..=6).all(|n| yard.crate_is(n, "state.wet")));
    // Nothing is shown of it: in a shower everything outdoors is wet, and drips would take the places fires need.
    let world = yard.app.world_mut();
    let drips = FxSource::Record(RecordId::new("wet_drips"));
    assert_eq!(world.query::<&StandingFx>().iter(world).filter(|fx| fx.effect == drips).count(), 0);
}

/// Off, a bolt is only a bolt.
#[test]
fn off_nothing_lasts() {
    let mut yard = yard();
    press(yard.app.world_mut(), "reacts", None).expect("the switch");
    yard.ticks(3);
    let (dummy, well) = (yard.dummy, yard.health(yard.dummy));
    yard.cast_at_crate("ember_dart", 3);
    yard.cast("frost_dart", Vec3::new(0.0, 0.0, 3.0));
    assert!((1..=6).all(|n| !yard.crate_is(n, "state")) && yard.patches() == 0);
    yard.cast_at_body("ember_dart", dummy);
    let struck = yard.health(dummy);
    assert!(struck < well, "the bolt itself hurts");
    yard.seconds(3);
    assert!(yard.health(dummy) >= struck, "nothing burns on");
}
