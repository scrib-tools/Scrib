//! CB-28 is reachable (scene `level-archer`): the real level file, its sparring partner spawned and armed the way the game does it,
//! shooting at a player who stands where the camera drops them. No install: records made up under the level's ids
//! ([`super::archery_tests`] checks those on one), clips of a made-up length.

use bevy::prelude::*;
use mw_actors_bevy::held::EquippedHeld;
use mw_game_core::player::{PlayerAvatar, PlayerBody};
use mw_player_bevy::PLAYER_CHARACTER;
use mw_player_bevy::combat::{PlayerCombat, Wielded};
use mw_player_bevy::dummy::{self, Sparring};
use mw_player_bevy::fighter_arms::Quiver;
use mw_rpg_bevy::dialogue::Rpg;
use mw_rpg_bevy::shot::ShotsInFlight;
use sf_action::{ActionState, CharacterId, CharacterParams, RuleKey};
use sf_action_bevy::{ActionBody, ActionCharacter};
use sf_character::{Hand, HeldItem};
use sf_character_bevy::Character;
use sf_combat::tokens::TokenKind;
use sf_combat_bevy::npc::TokenLedger;
use sf_combat_bevy::npc_shot::Launcher;
use sf_combat_bevy::{Combatant, HitLanded};
use sf_controller::{Locomotion, MoverParams};
use sf_coords::WorldPos;
use sf_level::Level;
use sf_records::RecordId;
use sf_rpg::{Attrs, Holder, PlayerId, RpgCommand};
use sf_tunables_bevy::{SetBy, SetTunable};
use tes3::esp::WeaponType;

const LEVEL: &str = "archer";
const PLAYERS_ARROWS: u32 = 7;

pub(super) fn level() -> Level {
    crate::level::find(LEVEL).expect("the level loads").1
}

/// The archer's weapon and its ammunition.
pub(super) fn carried(level: &Level) -> impl Iterator<Item = (&str, WeaponType)> {
    let carries = &level.spawn("sparring-archer").expect("the archer").carries;
    assert_eq!(carries.len(), 2);
    carries.iter().map(|(id, _)| id.as_str()).zip([WeaponType::MarksmanBow, WeaponType::Arrow])
}

/// Who struck whom.
#[derive(Resource, Default)]
struct Hits(Vec<(Entity, Entity)>);

struct Yard {
    app: App,
    player: Entity,
    archer: Entity,
}

/// The level as the scene opens it but for `npc` (the enemies' switch), the archer with `arrows` left and on its feet.
fn yard(npc: bool, arrows: u32) -> Yard {
    let level = level();
    let sword = level.player_held.iter().map(|id| (id.as_str(), WeaponType::LongBladeOneHand));
    let mut app = super::archery_tests::game(&level, super::archery_tests::records(carried(&level).chain(sword)));
    dummy::add(&mut app);
    app.init_resource::<Hits>().add_systems(Update, super::equip_player);
    app.add_systems(FixedLast, |mut m: MessageReader<HitLanded>, mut h: ResMut<Hits>| h.0.extend(m.read().map(|m| (m.attacker, m.defender))));
    // The very arrows the archer shoots are in the player's pack too.
    let arrow = RecordId::new(carried(&level).nth(1).unwrap().0);
    let item = RpgCommand::AddItem { holder: Holder::Player(PlayerId::HOST), item: arrow, count: PLAYERS_ARROWS, attrs: Attrs::new() };
    app.world_mut().resource_mut::<Rpg>().state.pc.apply(item).unwrap();
    let start = level.spawn("start").expect("a start").at;
    let stand = ActionBody::new(Locomotion::new(WorldPos::from_f64(start.as_dvec3()), std::f32::consts::PI), MoverParams::default(), WorldPos::ORIGIN);
    let who = ActionCharacter::new(PLAYER_CHARACTER, ActionState::new(RuleKey::of("loco")), CharacterParams::default());
    let player = app.world_mut().spawn((PlayerBody, who, stand, Transform::IDENTITY)).id();
    app.world_mut().spawn((PlayerAvatar, Character::record("NPC_", RecordId::new("player")), ChildOf(player)));
    super::archery_tests::open(&mut app, &level);
    let archer = app.world_mut().query_filtered::<Entity, With<Sparring>>().single(app.world()).expect("one archer");
    app.world_mut().get_mut::<Quiver>(archer).expect("the level fills it").left = arrows;
    let mut yard = Yard { app, player, archer };
    yard.set("mw.combat.ranged.enabled", true);
    yard.set("mw.combat.ranged.npc.enabled", npc);
    yard.ticks(3);
    // What each avatar holds; its model needs an install.
    for (body, weapon) in [(player, level.player_held[0].as_str()), (archer, carried(&level).next().unwrap().0)] {
        let avatar = yard.app.world().get::<Children>(body).unwrap()[0];
        assert_eq!(yard.app.world().get::<EquippedHeld>(avatar).expect("it holds something").0, [weapon]);
        let mut character = yard.app.world_mut().get_mut::<Character>(avatar).unwrap();
        let Character::Record { state, .. } = &mut *character else { unreachable!() };
        let model = sf_vfs::VfsPath::new("a.nif").unwrap();
        state.held = Some(vec![HeldItem { item: RecordId::new(weapon), model, hand: Hand::Main, drawn: None, sheathed: None, light: None }]);
    }
    yard
}

impl Yard {
    fn ticks(&mut self, n: usize) {
        for _ in 0..n {
            self.app.update();
        }
    }

    fn set(&mut self, name: &str, to: impl ToString) {
        self.app.world_mut().write_message(SetTunable::new(name, to.to_string(), SetBy::Console));
    }

    /// Ticks until `done`, at most `n`; whether it came.
    fn until(&mut self, n: usize, done: impl Fn(&Self) -> bool) -> bool {
        (0..n).any(|_| {
            self.ticks(1);
            done(self)
        })
    }

    fn get<C: Component>(&self) -> Option<&C> {
        self.app.world().get::<C>(self.archer)
    }

    fn left(&self) -> u32 {
        self.get::<Quiver>().unwrap().left
    }

    /// The archer plays `mov` of the class whose sheet is `sheet`.
    fn plays(&self, sheet: &str, mov: &str) -> bool {
        let class = self.app.world().resource::<PlayerCombat>().classes.iter().find(|c| c.sheet.id == sheet).unwrap();
        self.get::<ActionCharacter>().unwrap().state.mov == class.sheet.rule_key(mov)
    }

    /// It fights by the sword's sheet, as one who has no launcher.
    fn is_a_swordsman(&self) -> bool {
        let sword = self.app.world().resource::<PlayerCombat>().sheet.as_ref().unwrap().key;
        self.get::<Combatant>().unwrap().fighter.moveset == sword
            && self.get::<ActionCharacter>().unwrap().state.mode.moveset == Some(sword)
            && self.get::<Combatant>().unwrap().withheld == sf_action::ClassSet::EMPTY
            && self.get::<Wielded>().is_none()
            && self.get::<Launcher>().is_none()
    }

    fn hits(&self) -> &[(Entity, Entity)] {
        &self.app.world().resource::<Hits>().0
    }

    fn holds_a_token(&self) -> bool {
        let who: CharacterId = self.get::<ActionCharacter>().unwrap().id;
        self.app.world().resource::<TokenLedger>().book.holds(who, PLAYER_CHARACTER, TokenKind::Ranged)
    }

    fn players_arrows(&self) -> u32 {
        self.app.world().resource::<Rpg>().state.pc.loadout.inventory().stacks().iter().map(|s| s.count).sum()
    }
}

/// The player who stands there is hit within 5 s, by the archer, for one arrow of its own, and by every other arrow too: at full
/// skill, for how wide a poorer archer shoots hangs on the tick its draw begins. What it brought is all it ever
/// shoots, and out of it it is a swordsman again.
#[test]
fn a_standing_player_is_hit_and_the_quiver_runs_out() {
    let mut yard = yard(true, 3);
    yard.set("combat.npc.skill.default", 1.0);
    assert!(yard.until(300, |y| !y.hits().is_empty()), "hit within 5 s; {} left, {:?}", yard.left(), yard.get::<ActionCharacter>().unwrap().state);
    assert_eq!((yard.hits(), yard.left()), (&[(yard.archer, yard.player)][..], 2));
    assert!(yard.until(1200, |y| y.left() == 0), "it shoots on");
    assert!(yard.until(120, Yard::is_a_swordsman));
    assert_eq!(yard.hits(), [(yard.archer, yard.player); 3]);
    let flies = yard.until(600, |y| !y.app.world().resource::<ShotsInFlight>().is_empty());
    assert!(!flies && yard.left() == 0);
    assert_eq!(yard.players_arrows(), PLAYERS_ARROWS);
}

/// Off, today's enemy: the sword's sheet, nothing drawn, no arrow; on again, it shoots.
#[test]
fn with_the_switch_off_it_swings_the_bow() {
    let mut yard = yard(false, 3);
    for _ in 0..200 {
        yard.ticks(1);
        assert!(yard.is_a_swordsman());
    }
    assert_eq!(yard.left(), 3);
    yard.set("mw.combat.ranged.npc.enabled", true);
    assert!(yard.until(600, |y| y.left() == 2), "on, it backs off and shoots");
    // The enemies' switch needs the players'.
    yard.set("mw.combat.ranged.enabled", false);
    assert!(yard.until(120, Yard::is_a_swordsman));
}

/// The switch goes off in mid-draw: the draw is dropped, the arrow and the token are kept by nobody.
#[test]
fn the_switch_off_in_mid_draw_drops_it() {
    let mut yard = yard(true, 3);
    assert!(yard.until(300, |y| y.plays("bow", "draw")));
    yard.ticks(20);
    assert!(yard.plays("bow", "draw") && yard.holds_a_token() && yard.get::<Launcher>().is_some());
    yard.set("mw.combat.ranged.npc.enabled", false);
    assert!(yard.until(30, Yard::is_a_swordsman));
    assert!(!yard.holds_a_token() && yard.left() == 3);
    yard.ticks(60);
    assert_eq!(yard.left(), 3);
}

/// The scene has both switches on, the archer stands 15 m from the player with nothing between them, a wall two steps beside.
#[test]
fn the_scene_opens_on_the_archer() {
    let level = level();
    let (eye, start) = (level.cameras[0].eye, level.spawn("start").expect("a start").at);
    assert!((eye.x - start.x).abs() < 1e-3 && (eye.z - start.z).abs() < 1e-3);
    assert!((level.spawn("sparring-archer").unwrap().at.distance(start) - 15.0).abs() < 1e-3);
    let scenes = mw_base::GAME.text("scenes.ron");
    let scene = scenes.split("name: \"level-archer\"").nth(1).expect("the scene").split("name: \"").next().unwrap();
    for has in ["level: \"archer\"", "\"mw.combat.ranged.enabled=true\"", "\"mw.combat.ranged.npc.enabled=true\""] {
        assert!(scene.contains(has), "{has}");
    }
}
