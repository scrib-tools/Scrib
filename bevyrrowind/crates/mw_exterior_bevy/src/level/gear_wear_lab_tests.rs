//! The worn-out gear level's reach (`levels/gear-wear.ron`, scene `level-gear-wear`, check WR-1): the level and its panel
//! load, the scene switches the wear on, the player has the level's gear on at its conditions and in their hands, and
//! ordinary blows break every piece of it. The records are made up under the level's ids; the real ones need an install.
use std::sync::Arc;

use bevy::prelude::*;
use mw_actors_bevy::held::EquippedHeld;
use mw_combat::DEFAULT_ATTACK;
use mw_game_core::player::{PlayerAvatar, PlayerBody};
use mw_player_bevy::combat::Wielded;
use mw_player_bevy::dummy::{DUMMY_RECORD, DummyKind, SparringAvatar};
use mw_player_bevy::hit_feel::ARMOUR_SLOTS;
use mw_rpg::item_health;
use mw_rpg_bevy::dialogue::Rpg;
use mw_rpg_bevy::inventory::ItemRecords;
use mw_rpg_bevy::item_use::UseItemRequest;
use sf_action::TagId;
use sf_action_bevy::ActionTick;
use sf_character_bevy::Character;
use sf_combat::{DamageType, Dealt, GuardResult, Side, Tier};
use sf_combat_bevy::{HitLanded, HitMaterial};
use sf_coords::WorldPos;
use sf_level::Level;
use sf_records::{RecordDb, RecordId};
use sf_rpg::{PlayerId, StackId};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_ui_bevy::Toasts;
use tes3::esp::{Armor, ArmorType, Weapon, WeaponType};

use super::alchemy_lab_tests::on_in_the_scene;
use crate::level::{ActiveLevel, LevelSetup, worldspace};

const LEVEL: &str = "gear-wear";
const SWITCH: &str = "mw.rules.item_wear";
const SWORD: &str = "iron longsword";
const SHIELD: &str = "iron_towershield";
const ARMOUR: [(&str, ArmorType); 3] = [("iron_cuirass", ArmorType::Cuirass), ("iron_helmet", ArmorType::Helmet), ("iron boots", ArmorType::Boots)];
/// Condition of the made-up records when whole.
const WHOLE: u16 = 100;

fn level() -> Level {
    crate::level::find(LEVEL).expect("the level loads").1
}

pub(super) fn db() -> Arc<RecordDb> {
    let mut db = Arc::into_inner(mw_rpg_bevy::effects::test_records::db(&[])).expect("unshared");
    let src = db.add_source("gear", &[]);
    let mut sword = Weapon { id: SWORD.into(), ..Default::default() };
    (sword.data.weapon_type, sword.data.health) = (WeaponType::LongBladeOneHand, WHOLE);
    db.define(src, RecordId::new(SWORD), sword).unwrap();
    let _ = db.register::<Armor>("ARMO");
    for (id, kind) in ARMOUR.into_iter().chain([(SHIELD, ArmorType::Shield)]) {
        let mut piece = Armor { id: id.into(), ..Default::default() };
        (piece.data.armor_type, piece.data.health) = (kind, u32::from(WHOLE));
        db.define(src, RecordId::new(id), piece).unwrap();
    }
    Arc::new(db)
}

struct Fight {
    app: App,
    player: Entity,
    avatar: Entity,
    partner: Entity,
    partner_avatar: Entity,
}

impl Fight {
    /// The level's player and partner, their bodies there at once, the switch as the scene sets it.
    fn new() -> Self {
        let level = level();
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, TunablesPlugin)).init_resource::<ActionTick>().init_resource::<Toasts>().add_message::<HitLanded>();
        let db = db();
        mw_rpg_bevy::stats::add(&mut app, Some(db.clone()));
        app.insert_resource(Rpg::new(db.clone()).expect("rpg host")).insert_resource(ItemRecords(db));
        mw_rpg_bevy::item_use::add(&mut app);
        mw_rpg_bevy::wear::add(&mut app);
        super::add(&mut app, &level);
        app.insert_resource(ActiveLevel(LevelSetup {
            level: Arc::new(level),
            worldspace: worldspace(LEVEL),
            actors: Arc::from(Vec::new()),
            placed: Vec::new(),
            solids: Vec::new(),
            texture_lab: None,
            rock_lab: None,
            camera: String::new(),
        }));
        crate::level::hold(&mut app);
        app.update();
        let on = on_in_the_scene("level-gear-wear", LEVEL, "WR-1", SWITCH);
        app.world_mut().write_message(SetTunable::new(SWITCH, on.to_string(), SetBy::Console));

        let body = HitMaterial { body: vec![TagId::of("flesh"); ARMOUR_SLOTS.len()], guard: None };
        let wielded = Wielded { weapon: Some(RecordId::new(SWORD)), class: 0 };
        let player = app.world_mut().spawn((PlayerBody, wielded, body)).id();
        let avatar = app.world_mut().spawn(PlayerAvatar).id();
        let partner = app.world_mut().spawn(Character::record(mw_actors::NPC_KIND, RecordId::new(DUMMY_RECORD))).id();
        let partner_avatar = app.world_mut().spawn(SparringAvatar).id();
        let mut fight = Self { app, player, avatar, partner, partner_avatar };
        fight.ticks(3);
        fight
    }

    fn ticks(&mut self, n: usize) {
        for _ in 0..n {
            self.app.update();
            self.app.world_mut().run_schedule(FixedUpdate);
        }
    }

    /// One blow of the rules' plain strength that takes 1 point of the armour's.
    fn blow(&mut self, attacker: Entity, defender: Entity, guard: GuardResult) {
        self.app.world_mut().write_message(HitLanded {
            attacker,
            defender,
            hit: 0,
            point: WorldPos::ORIGIN,
            kind: TagId::of("slash"),
            tier: Tier::Small,
            side: Side::Front,
            guard,
            feel: TagId::of("medium"),
            credit: Some(attacker),
            damage: Dealt::from_packet(&[(DamageType::default(), DEFAULT_ATTACK)]),
            buildup: Dealt::default(),
            push: 0.0,
            raw: DEFAULT_ATTACK,
            absorbed: 1.0,
            note: None,
            token: None,
        });
        self.ticks(2);
    }

    /// `item` in the bag: its stack, its condition, whether it is on.
    fn piece(&self, item: &str) -> (StackId, i32, bool) {
        let loadout = &self.app.world().resource::<Rpg>().state.pc.loadout;
        let stack = loadout.inventory().stacks().iter().find(|s| s.item == RecordId::new(item)).unwrap_or_else(|| panic!("{item} in the bag"));
        (stack.id, item_health(&stack.attrs, i32::from(WHOLE)), loadout.is_equipped(stack.id))
    }

    fn held(&self, avatar: Entity) -> Vec<String> {
        self.app.world().get::<EquippedHeld>(avatar).expect("something held").0.clone()
    }

    fn told(&self) -> usize {
        self.app.world().resource::<Toasts>().queue().visible().len()
    }
}

#[test]
fn the_worn_out_gear_level_and_its_panel_load() {
    let level = level();
    let start = level.spawn("start").expect("a start").at;
    let partners: Vec<_> = level.spawns.iter().filter(|s| DummyKind::of_spawn(&s.name) == Some(DummyKind::Sparring)).collect();
    assert!(matches!(partners[..], [p] if p.at.distance(start) <= 4.0), "one partner a few steps ahead: {partners:?}");
    assert_eq!(level.player_held, [SWORD], "the partner's sword, the one the blade was measured on");
    let kit = crate::level::kit::find(LEVEL).expect("the kit parses").expect("the level has a kit");
    assert_eq!(kit.tunables().collect::<Vec<_>>(), [SWITCH]);
    assert_eq!(kit.checks.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["WR-1"]);
}

/// The player has the level's gear on, each piece at its condition, and in their hands instead of `player_held`.
#[test]
fn the_player_wears_the_levels_gear_and_the_partner_holds_its_sword() {
    let mut fight = Fight::new();
    let level = level();
    assert_eq!(level.player_worn.len(), 5);
    for worn in &level.player_worn {
        let (_, condition, on) = fight.piece(&worn.item);
        assert!(on, "{} is on", worn.item);
        assert_eq!(u32::try_from(condition).ok(), worn.condition, "{}", worn.item);
    }
    assert_eq!(fight.held(fight.avatar), [SWORD, SHIELD], "their own, not the level's one sword");
    assert_eq!(fight.held(fight.partner_avatar), [SWORD]);
    // A body that appears once the gear is on: both systems see it in the same frame, the gear wins.
    let late = fight.app.world_mut().spawn(PlayerAvatar).id();
    fight.ticks(2);
    assert_eq!(fight.held(late), [SWORD, SHIELD]);
}

#[test]
fn ordinary_blows_break_every_piece_and_it_stays_off() {
    let mut fight = Fight::new();
    let (player, partner) = (fight.player, fight.partner);
    for left in (0..5).rev() {
        assert!(fight.piece(SWORD).2);
        fight.blow(player, partner, GuardResult::Unguarded);
        assert_eq!(fight.piece(SWORD).1, left);
    }
    assert_eq!((fight.piece(SWORD).2, fight.told()), (false, 1), "the fifth hit breaks the sword, and the player is told");
    assert_eq!(fight.held(fight.avatar), [SHIELD], "gone from the hand, and the level's sword does not come back");
    for _ in 0..3 {
        assert!(fight.piece(SHIELD).2);
        fight.blow(partner, player, GuardResult::Held);
    }
    assert!(!fight.piece(SHIELD).2, "three blocks break the shield");
    assert!(fight.held(fight.avatar).is_empty());
    let on = |f: &Fight| ARMOUR.iter().filter(|(item, _)| f.piece(item).2).count();
    let mut before = on(&fight);
    assert_eq!(before, 3);
    for tick in 0..120 {
        fight.app.world_mut().resource_mut::<ActionTick>().0.0 = tick;
        fight.blow(partner, player, GuardResult::Unguarded);
        let now = on(&fight);
        assert!(before - now <= 1, "one blow, one piece at most");
        before = now;
    }
    assert_eq!(before, 0, "all the armour broke");
    for item in [SWORD, SHIELD].into_iter().chain(ARMOUR.map(|(item, _)| item)) {
        let stack = fight.piece(item).0;
        fight.app.world_mut().write_message(UseItemRequest { player: PlayerId::HOST, stack, slot: None });
        fight.ticks(1);
        assert!(!fight.piece(item).2, "{item} is broken: it does not go on again");
    }
}

/// Over the real install: every id is there and goes on, its condition below what the piece has when whole.
#[test]
#[ignore = "needs a Morrowind install; proves what check WR-1 asks for is on the player"]
fn real_install_the_gear_goes_on_worn_out() {
    let db = mw_testkit::vanilla().expect("a Morrowind install").db.clone();
    let mut rpg = Rpg::new(db.clone()).expect("rpg host");
    for worn in level().player_worn {
        let id = RecordId::new(&worn.item);
        let whole = mw_rpg::trade_item(&db, &id).and_then(|t| t.max_health).unwrap_or_else(|| panic!("{} has a condition", worn.item));
        let condition = i32::try_from(worn.condition.expect("a condition")).unwrap();
        assert!(condition < whole, "{}: {condition} of {whole}", worn.item);
        mw_rpg_bevy::wear::put_on(&mut rpg, &worn.item, worn.condition).expect("goes on");
        let loadout = &rpg.state.pc.loadout;
        assert!(loadout.inventory().stacks().iter().any(|s| s.item == id && loadout.is_equipped(s.id)), "{} is on", worn.item);
    }
}
