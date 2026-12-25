//! CB-WORDS is reachable (scene `level-spell-words`): the real level, spells and panel, the attacker spawned and armed the way
//! the game does it. No install: people and the sword are records made up under the level's ids.

use bevy::prelude::*;
use mw_game_core::player::{HOST_KEY, PlayerAvatar, PlayerBody};
use mw_player_bevy::dummy::{self, Sparring};
use mw_player_bevy::vitals::CombatSheet;
use mw_player_bevy::PLAYER_CHARACTER;
use mw_rpg_bevy::cast::readied::PickSpell;
use mw_rpg_bevy::effects::test_records::{NPC, words_db};
use sf_action::{ActionState, CharacterParams, RuleKey, ViewDir};
use sf_action_bevy::{ActionBody, ActionCharacter};
use sf_character_bevy::Character;
use sf_combat_bevy::{CastCue, CastMoment, HitLanded};
use sf_controller::{Locomotion, MoverParams};
use sf_controller_bevy::Mover;
use sf_coords::WorldPos;
use sf_effects_bevy::EffectIndex;
use sf_records::RecordId;
use sf_scenekit_bevy::press;
use sf_stats_bevy::sf_stats::{Role, StatOwner};
use sf_stats_bevy::{StatTableRes, Stats};
use sf_tunables_bevy::{SetBy, SetTunable};
use tes3::esp::WeaponType;

const PLAYER: StatOwner = StatOwner::Player(HOST_KEY);

#[derive(Resource, Default)]
struct Struck(usize);

struct Yard {
    app: App,
    player: Entity,
    attacker: Entity,
    target: StatOwner,
    foe: StatOwner,
}

/// The level as the scene opens it, with the scene's own switches.
fn yard() -> Yard {
    let level = crate::level::find("spell-words").expect("the level loads").1;
    let sword = level.player_held.iter().map(|id| (id.as_str(), WeaponType::LongBladeOneHand));
    let db = super::archery_tests::records_over(words_db(&[]), sword);
    let mut app = super::archery_tests::game_with(&level, db.clone(), |app| {
        mw_rpg_bevy::stats::add(app, Some(db));
        dummy::add(app);
    });
    app.init_resource::<Struck>().add_systems(Update, super::equip_player);
    app.add_systems(FixedLast, |mut m: MessageReader<HitLanded>, mut s: ResMut<Struck>| s.0 += m.read().count());
    let at = |name: &str| WorldPos::from_f64(level.spawn(name).expect("a spawn").at.as_dvec3());
    let yaw = std::f32::consts::PI;
    let mut who = ActionCharacter::new(PLAYER_CHARACTER, ActionState::new(RuleKey::of("loco")), CharacterParams::default());
    who.command.view = ViewDir { yaw, pitch: 0.0 };
    let stand = ActionBody::new(Locomotion::new(at("start"), yaw), MoverParams::default(), WorldPos::ORIGIN);
    let player = app.world_mut().spawn((PlayerBody, who, stand, Transform::IDENTITY)).id();
    app.world_mut().spawn((PlayerAvatar, Character::record("NPC_", RecordId::new("player")), ChildOf(player)));
    let mover = Mover::new(at("target"), 0.0, MoverParams::default(), WorldPos::ORIGIN);
    let target = app.world_mut().spawn((Character::record("CREA", RecordId::new("rat")), mover)).id();
    super::archery_tests::open(&mut app, &level);
    let attacker = app.world_mut().query_filtered::<Entity, With<Sparring>>().single(app.world()).expect("one attacker");
    // The dressed record is the install's.
    let avatar = app.world().get::<Children>(attacker).unwrap()[0];
    app.world_mut().entity_mut(avatar).insert(Character::record("NPC_", RecordId::new(NPC)));
    let scenes = mw_base::GAME.text("scenes.ron");
    let scene = scenes.split("name: \"level-spell-words\"").nth(1).unwrap().split("name: \"").next().unwrap();
    let sets: Vec<(&str, &str)> = scene.split('"').filter_map(|s| s.split_once('=')).collect();
    assert_eq!(sets.len(), 3);
    for (id, value) in sets {
        app.world_mut().write_message(SetTunable::new(id, value.to_owned(), SetBy::Console));
    }
    (0..60).for_each(|_| app.update());
    let target = app.world().get::<Stats>(target).expect("the target has a sheet").owner;
    let foe = app.world().get::<CombatSheet>(attacker).expect("the attacker has a sheet").owner;
    Yard { app, player, attacker, target, foe }
}

impl Yard {
    fn ticks(&mut self, n: usize) {
        (0..n).for_each(|_| self.app.update());
    }

    fn pool(&self, who: StatOwner, role: Role) -> f32 {
        let world = self.app.world();
        let table = &world.resource::<StatTableRes>().0;
        let e = world.resource::<EffectIndex>().get(who).expect("has effects");
        world.get::<Stats>(e).unwrap().view(table).current(table.role(role).unwrap())
    }

    /// The attacker's blow on the player, as combat tells it.
    fn blow(&mut self) {
        let hit = HitLanded {
            attacker: self.attacker,
            defender: self.player,
            hit: 0,
            point: WorldPos::ORIGIN,
            kind: sf_action::TagId::of("slash"),
            tier: sf_combat::Tier::Small,
            side: sf_combat::Side::Front,
            guard: sf_combat::GuardResult::Unguarded,
            feel: sf_action::TagId::of("medium"),
            credit: None,
            damage: sf_combat::Dealt::default(),
            buildup: sf_combat::Dealt::default(),
            push: 0.0,
            raw: 0.0,
            absorbed: 0.0,
            note: None,
            token: None,
        };
        self.app.world_mut().write_message(hit);
        self.ticks(4);
    }

    fn cast(&mut self, spell: &str) {
        self.app.world_mut().write_message(PickSpell(RecordId::new(spell)));
        self.ticks(3);
        self.app.world_mut().write_message(CastCue { who: self.player, at: CastMoment::Start });
        self.ticks(150);
    }
}

/// Each spell can be paid from full magicka, and the two that fly hurt the target.
#[test]
fn from_full_each_spell_is_paid_and_a_bolt_hurts_the_target() {
    for spell in ["ember_dart", "great_ember", "mending_breath", "ember_ward"] {
        let mut yard = yard();
        press(yard.app.world_mut(), "fill", None).unwrap();
        yard.ticks(3);
        let (full, well) = (yard.pool(PLAYER, Role::Mana), yard.pool(yard.target, Role::Health));
        yard.cast(spell);
        let flies = spell.contains("ember") && spell != "ember_ward";
        assert_eq!(yard.pool(yard.target, Role::Health) < well, flies, "{spell}");
        // A tap of the held one pays nothing back: its first pulse is out.
        assert!(yard.pool(PLAYER, Role::Mana) < full, "{spell} is not paid from {full}");
        assert_eq!(yard.app.world().resource::<Struck>().0, 0, "nobody disturbs");
    }
}

/// The attacker stands until the panel's row is pressed; then it comes and swings, and its blow burns it under the ward. A bolt hurts it too.
#[test]
fn the_panel_starts_the_attacker_and_the_ward_burns_it() {
    let mut yard = yard();
    let well = yard.pool(yard.foe, Role::Health);
    yard.cast("ember_ward");
    yard.ticks(150);
    assert_eq!((yard.app.world().resource::<Struck>().0, yard.pool(yard.foe, Role::Health).to_bits()), (0, well.to_bits()));
    press(yard.app.world_mut(), "attacker", None).expect("the row runs");
    let at = |yard: &Yard, e| yard.app.world().get::<ActionBody>(e).unwrap().loco.position;
    let close = |yard: &Yard| at(yard, yard.player).delta_f32(at(yard, yard.attacker)).length();
    let mov = |yard: &Yard| yard.app.world().get::<ActionCharacter>(yard.attacker).unwrap().state.mov;
    let swings = |yard: &mut Yard| (0..400).any(|_| {
        yard.ticks(1);
        close(yard) < 1.5 && mov(yard) != RuleKey::of("loco")
    });
    assert!(swings(&mut yard), "it comes and swings");
    // Whether the swing's blade meets the player is not shown here (no clips, no install): its blow is written.
    yard.blow();
    assert!(yard.pool(yard.foe, Role::Health) < well, "the ward burns it");
    press(yard.app.world_mut(), "attacker", None).expect("and off again");
    yard.ticks(300);
    assert!(!swings(&mut yard), "it stands again");

    let well = yard.pool(yard.foe, Role::Health);
    let to = at(&yard, yard.player).delta_f32(at(&yard, yard.attacker));
    yard.app.world_mut().get_mut::<ActionCharacter>(yard.player).unwrap().command.view = ViewDir { yaw: to.x.atan2(to.z), pitch: 0.0 };
    yard.cast("ember_dart");
    assert!(yard.pool(yard.foe, Role::Health) < well, "a bolt hurts whose sheet is on its dressed character");
}

/// The panel's row begins a spell while the words are on, and says so while they are off.
#[test]
fn the_panel_opens_the_window_for_a_spell_from_words() {
    let mut yard = yard();
    let said = press(yard.app.world_mut(), "make", None).expect("the row runs");
    assert!(format!("{said:?}").contains("make a spell"), "{said:?}");
    yard.app.world_mut().resource_mut::<sf_effects_bevy::WordsEnabled>().0 = false;
    let said = press(yard.app.world_mut(), "make", None).expect("the row runs");
    assert!(format!("{said:?}").contains("magic-words-off"), "{said:?}");
}
