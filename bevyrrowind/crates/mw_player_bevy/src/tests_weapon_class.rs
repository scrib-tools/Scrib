//! Weapon classes (combat-adapter.md "Weapon classes as data"): a row of a made-up file picks the sheet and the clips;
//! a weapon changed in a swing or a draw waits; every weapon type has a class in the shipped file.

use mw_combat::weapon_classes::{WEAPON_TYPES, WeaponClasses};
use sf_action_bevy::PlayerAction;
use sf_character::{CharacterState, Hand, HeldItem};
use sf_character_bevy::Character;
use sf_combat_bevy::Combatant;
use tes3::esp::{Weapon, WeaponData, WeaponType};

use super::*;
use crate::combat::{PlayerCombat, Stance, Wielded};
use crate::tests::{action, app_setup, hold_key, mock};

/// Every weapon type of the records.
const TYPES: [WeaponType; 14] = [
    WeaponType::ShortBladeOneHand, WeaponType::LongBladeOneHand, WeaponType::LongBladeTwoClose, WeaponType::BluntOneHand, WeaponType::BluntTwoClose,
    WeaponType::BluntTwoWide, WeaponType::SpearTwoWide, WeaponType::AxeOneHand, WeaponType::AxeTwoHand, WeaponType::MarksmanBow,
    WeaponType::MarksmanCrossbow, WeaponType::MarksmanThrown, WeaponType::Arrow, WeaponType::Bolt,
];

/// The records of a blade (`zorp_blade`, 4-12) and a bow (`zorp_bow`), and `player`'s avatar holding `item`.
pub(crate) fn hold(app: &mut App, player: Entity, item: &str) -> Entity {
    let mut db = RecordDb::new();
    db.register::<Weapon>("WEAP").unwrap();
    let src = db.add_source("test", &[]);
    for (id, weapon_type) in [("zorp_blade", WeaponType::LongBladeOneHand), ("zorp_bow", WeaponType::MarksmanBow)] {
        let data = WeaponData { weapon_type, chop_min: 4, chop_max: 12, slash_min: 4, slash_max: 12, thrust_min: 4, thrust_max: 12, ..Default::default() };
        db.define(src, RecordId::new(id), Weapon { id: id.into(), data, ..Default::default() }).unwrap();
    }
    let rules = mw_actors::equip::EquipRules::from_db(&db);
    defense::systems(app, defense::DefenseRecords::new(Arc::new(db), rules, 1.0));
    let avatar = app.world_mut().spawn((Character::record("NPC_", RecordId::new("player")), ChildOf(player))).id();
    give(app, avatar, item);
    avatar
}

/// `avatar` holds `item` from now on.
fn give(app: &mut App, avatar: Entity, item: &str) {
    let held = HeldItem { item: RecordId::new(item), model: sf_vfs::VfsPath::new("a.nif").unwrap(), hand: Hand::Main, drawn: None, sheathed: None, light: None };
    let mut c = app.world_mut().get_mut::<Character>(avatar).unwrap();
    let Character::Record { state, .. } = &mut *c else { panic!("a record character") };
    let state: &mut CharacterState = state;
    state.held = Some(vec![held]);
}

/// Every type plays the sword's sheet but the launchers with `mw.combat.ranged.enabled` on; their own sheets need their clips.
#[test]
fn the_shipped_classes_cover_every_weapon_type_and_only_launchers_leave_the_sword_sheet() {
    let sheet = sf_combat::load(&mw_combat::SWORD_1H, &|_: &str| Some(1.0)).unwrap();
    let clips = |slots: Vec<String>| PlayerClips { slots: slots.iter().map(|s| tests_combat::stance_clip(s, 1.0, "x", 0.1)).collect(), ..PlayerClips::default() };
    let combat = PlayerCombat::new(Some(sheet.clone()), &clips(player_slots()), &mw_combat::windows::WindowParams::default());
    let words: Vec<&str> = std::iter::once("none").chain(TYPES.map(defense::type_word)).collect();
    assert_eq!(words.iter().collect::<std::collections::BTreeSet<_>>(), WEAPON_TYPES.iter().collect(), "the file's words are the record types");
    for (ranged, own) in [(false, vec![]), (true, vec!["bow", "crossbow", "thrown"])] {
        let of = |w: &str| &combat.classes[combat.class_of(w, ranged)];
        assert_eq!(words.iter().copied().filter(|w| of(w).sheet.key != sheet.key).collect::<Vec<_>>(), own, "ranged {ranged}");
        assert_eq!(words.iter().copied().filter(|w| of(w).shoots()).collect::<Vec<_>>(), own, "ranged {ranged}");
    }
    assert!(combat.class_of("long_blade_1h", false) > 0 && combat.class_of("bow", false) == 0, "off, bows take the default row");
    assert_eq!(combat.class_sheets().iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["bow", "crossbow", "thrown"]);
}

/// A row `zorp` for bows, its sheet and clips made up: the bow plays them, the blade the default; a change waits for
/// the end of the draw (attacks withheld all along) and of the swing.
#[test]
fn a_made_up_class_plays_its_own_sheet_and_clips_and_a_change_waits_for_the_move() {
    let zorp = mw_combat::SWORD_1H.replacen("id: \"sword_1h\"", "id: \"zorp\"", 1);
    let mut files = PlayerFiles::from_base();
    files.classes = WeaponClasses { default: files.classes.default, ..WeaponClasses::from_ron(r#"(classes: { "zorp": (types: ["bow"], sheet: "zorp", draw: "Zorp@in", sheathe: "Zorp@out") })"#).unwrap() };
    files.movesets.insert("zorp".into(), zorp);
    assert!(["Zorp@in", "Zorp@out"].iter().all(|s| player_slots_with(&files).iter().any(|x| x == s)), "the host loads its clips");
    let clip = |slot: &str, len: f32| tests_combat::stance_clip(slot, len, mw_anim::events::EQUIP_ATTACH, len * 0.5);
    let mut slots: Vec<SlotClip> = mw_combat::sheet_slots(&mw_combat::SWORD_1H).unwrap().iter().map(|s| clip(s, tests_combat::slot_len(s).unwrap())).collect();
    slots.push(clip("Zorp@in", 0.5));
    let clips = PlayerClips { slots, files: Arc::new(files), ..PlayerClips::default() };
    let sheet = combat::load_sheet(&clips).expect("the sword sheet");
    let (mut app, player) = app_setup(60, &mw_controls_bevy::keymap(), |app| combat::add(app, Some(sheet.clone()), &clips));
    app.world_mut().entity_mut(player).insert(PlayerBody);
    let own = app.world().resource::<PlayerCombat>().class_sheets();
    assert_eq!(own.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["zorp"]);
    app.insert_resource(rules_with_rigs(&clips.files, &clips.slots, Some(&sheet), &own));
    let avatar = hold(&mut app, player, "zorp_bow");
    let run = |app: &mut App, n: usize| (0..n).for_each(|_| app.update());
    run(&mut app, 30);
    let moveset = |app: &App| {
        let (c, a) = (app.world().get::<Combatant>(player).unwrap(), app.world().get::<ActionCharacter>(player).unwrap());
        assert_eq!(Some(c.fighter.moveset), a.state.mode.moveset);
        c.fighter.moveset
    };
    let weapon = |app: &App| app.world().get::<Wielded>(player).unwrap().weapon.clone().unwrap();
    assert_eq!((moveset(&app), weapon(&app)), (own[0].key, RecordId::new("zorp_bow")));

    // The draw plays zorp's clip; the blade taken in it waits, the attacks stay withheld.
    hold_key(&mut app, KeyCode::KeyF, true);
    run(&mut app, 2);
    hold_key(&mut app, KeyCode::KeyF, false);
    give(&mut app, avatar, "zorp_blade");
    let mut drawing = 0;
    while let Stance::Changing(c) = *app.world().get::<Stance>(player).unwrap() {
        assert!((c.clip.length - 0.5).abs() < 0.02, "zorp's clip: {c:?}");
        assert!(app.world().get::<Combatant>(player).unwrap().withheld.contains(ActionClass::Light));
        assert_eq!(moveset(&app), own[0].key, "changed in the draw");
        drawing += 1;
        app.update();
    }
    assert!(drawing > 10, "{drawing}");
    run(&mut app, 2);
    assert_eq!((moveset(&app), weapon(&app)), (sheet.key, RecordId::new("zorp_blade")), "after the draw");

    // Mid-swing: the bow waits for the end of the sword's move.
    let attack = action(&mut app, PlayerAction::Button(ActionClass::Light));
    mock(&mut app, attack, true);
    run(&mut app, 4);
    app.world_mut().entity_mut(attack).insert(ActionMock::new(TriggerState::None, false, MockSpan::Manual));
    let light1 = sheet.rule_key("light1");
    let mov = |app: &App| app.world().get::<ActionCharacter>(player).unwrap().state.mov;
    assert_eq!(mov(&app), light1);
    give(&mut app, avatar, "zorp_bow");
    let mut swinging = 0;
    while mov(&app) == light1 && swinging < 300 {
        assert_eq!((moveset(&app), weapon(&app)), (sheet.key, RecordId::new("zorp_blade")), "changed in the swing");
        swinging += 1;
        app.update();
    }
    assert!((10..300).contains(&swinging), "{swinging}");
    run(&mut app, 2);
    assert_eq!((moveset(&app), weapon(&app)), (own[0].key, RecordId::new("zorp_bow")), "after the swing");
}

/// BG-397: the same item in the hand, another sheet: the blade is fitted again, from that sheet's segment.
#[test]
fn a_new_sheet_refits_the_blade_of_the_item_already_held() {
    use bevy_math::Vec3;
    use sf_character_bevy::{HeldProp, HeldProps};
    let compile = |text: &str| sf_combat::load(text, &|_: &str| Some(1.0)).unwrap();
    let sword = compile(&mw_combat::SWORD_1H);
    let zorp = compile(&mw_combat::SWORD_1H.replacen("id: \"sword_1h\"", "id: \"zorp\"", 1).replacen("radius: 0.08", "radius: 0.2", 1));
    let mut app = App::new();
    let mut data = sf_combat_bevy::CombatData::default();
    data.movesets.insert(sword.clone());
    data.movesets.insert(zorp.clone());
    app.insert_resource(data)
        .init_resource::<combat::BladeFits>()
        .insert_resource(combat::HeldPoints(Arc::new(|_: &HeldItem| Some(vec![Vec3::ZERO, Vec3::new(0.0, 0.0, -1.5)]))))
        .add_systems(Update, combat::fit_blades);
    let mount = sf_character::Mount { socket: "hand".into(), offset: bevy_math::Affine3A::IDENTITY };
    let item = HeldItem { item: RecordId::new("pike"), model: sf_vfs::VfsPath::new("a.nif").unwrap(), hand: Hand::Main, drawn: Some(mount), sheathed: None, light: None };
    let fighter = mw_combat::fighter(PLAYER_CHARACTER, &sword, 10.0, 10.0, (0.3, 1.8), true);
    let props = HeldProp::unmounted(item, Entity::PLACEHOLDER);
    let body = app.world_mut().spawn((Combatant::new(fighter), HeldProps::default())).id();
    app.world_mut().get_mut::<HeldProps>(body).unwrap().props.push(props);
    app.update();
    let blade = |app: &App| app.world().get::<Combatant>(body).unwrap().fighter.weapon;
    let of_sword = blade(&app);
    assert!(of_sword.tip() > sword.weapon.tip(), "fitted to the pike");
    // As `arm` changes it: the sheet's own blade, nothing new in the hand.
    let take = |app: &mut App, sheet: &CompiledSheet| {
        let mut c = app.world_mut().get_mut::<Combatant>(body).unwrap();
        (c.fighter.moveset, c.fighter.weapon) = (sheet.key, sheet.weapon);
        app.update();
    };
    take(&mut app, &zorp);
    assert!(blade(&app).tip() > zorp.weapon.tip(), "fitted again");
    assert_ne!(blade(&app), of_sword, "from its own segment");
    take(&mut app, &sword);
    assert_eq!(blade(&app), of_sword);
}

/// C8b: a class whose sheet includes another's moves: the host loads their clips too, and they compile into the class's
/// own sheet; the draw and the loose take their times from their clips' keys. Without its include's file: the sword.
#[test]
fn a_launcher_sheet_brings_its_includes_and_its_keys() {
    use sf_anim::Event;
    let mut files = PlayerFiles::from_base();
    files.classes = WeaponClasses { default: files.classes.default, ..WeaponClasses::from_ron(r#"(classes: { "bow": (types: ["bow"], ammo: ["arrow"], sheet: "bow", draw: "Bow@in", sheathe: "Bow@out") })"#).unwrap() };
    files.movesets.insert("bow".into(), mw_combat::shipped_sheet("bow").unwrap());
    let wanted = player_slots_with(&files);
    assert!(["shoot.bow.draw", "shoot.bow.hold", "shoot.bow.loose", "dodge.roll.fwd"].iter().all(|s| wanted.iter().any(|w| w == s)), "{wanted:?}");
    let mut slots: Vec<SlotClip> = mw_combat::sheet_slots(&mw_combat::SWORD_1H).unwrap().iter().map(|s| tests_combat::stance_clip(s, tests_combat::slot_len(s).unwrap(), "x", 0.1)).collect();
    let keyed = |slot: &str, len: f32, event: Event| {
        let mut c = tests_combat::stance_clip(slot, len, "x", 0.0);
        Arc::make_mut(&mut c.clip).events = vec![event];
        c
    };
    slots.push(keyed("shoot.bow.draw", 1.0, Event::window(0.5, 1.0, mw_anim::events::ATTACK_CHARGE)));
    slots.push(keyed("shoot.bow.hold", 0.1, Event::point(0.0, "x")));
    slots.push(keyed("shoot.bow.loose", 0.75, Event::point(0.25, mw_anim::events::ATTACK_RELEASE)));
    let clips = PlayerClips { slots, files: Arc::new(files), ..PlayerClips::default() };
    let sword = combat::load_sheet(&clips).unwrap();
    let combat = PlayerCombat::new(Some(sword.clone()), &clips, &mw_combat::windows::WindowParams::default());
    let bow = &combat.classes[combat.class_of("bow", true)].sheet;
    assert_eq!(bow.id, "bow");
    let moves = &bow.moves.moves;
    let draw = moves[&bow.rule_key("draw")].draw.unwrap();
    assert_eq!((draw.min.secs(), draw.full.secs(), draw.floor), (0.5, 1.0, 0.35));
    assert_eq!(moves[&draw.loose].hits[0].start, sf_action::ClockTime::from_secs(0.25), "the arrow leaves on the clip's key");
    assert!(moves.contains_key(&bow.rule_key("roll")) && !moves.contains_key(&bow.rule_key("light1")));

    let mut broken = (*clips.files).clone();
    broken.movesets.insert("bow".into(), mw_combat::shipped_sheet("bow").unwrap().replace("sheet: \"sword_1h\"", "sheet: \"gone\""));
    let broken = PlayerClips { files: Arc::new(broken), ..clips };
    let combat = PlayerCombat::new(Some(sword.clone()), &broken, &mw_combat::windows::WindowParams::default());
    assert_eq!(combat.classes[combat.class_of("bow", true)].sheet.key, sword.key);
}

/// A fighter that swings by the default sheet and is handed a weapon of a class of its own ends that swing first.
#[test]
fn a_fighter_handed_another_weapon_in_a_swing_ends_the_swing() {
    let compile = |text: &str| sf_combat::load(text, &|_: &str| Some(1.0)).unwrap();
    let sword = compile(&mw_combat::SWORD_1H);
    let zorp = compile(&mw_combat::SWORD_1H.replacen("id: \"sword_1h\"", "id: \"zorp\"", 1));
    let rows = WeaponClasses { default: PlayerFiles::from_base().classes.default, ..WeaponClasses::from_ron(r#"(classes: { "zorp": (types: ["bow"], sheet: "zorp", draw: "a", sheathe: "b") })"#).unwrap() };
    let classes = rows.rows().zip([&sword, &zorp]).map(|(row, sheet)| combat::ArmedClass { row: row.clone(), sheet: sheet.clone(), clips: combat::StanceClips::default() }).collect();
    let mut book = sf_combat_bevy::npc::TacticsBook::default();
    book.insert(&zorp, sf_combat::npc::Tactics::from_ron(r#"(sheet: "zorp", geometry: (arc_deg: 20.0), rows: [(move: "light1")])"#).unwrap());
    let mut app = App::new();
    app.insert_resource(PlayerCombat { sheet: Some(sword.clone()), classes }).init_resource::<combat::CombatTuning>().insert_resource(book);
    app.add_systems(Update, fighter_arms::arm_fighters);
    let id = sf_action::CharacterId(9);
    let mut who = ActionCharacter::new(id, sf_action::ActionState::new(sword.rule_key("light1")), sf_action::CharacterParams::default());
    who.state.mode.moveset = Some(sword.key);
    let fighter = mw_combat::fighter(id, &sword, 10.0, 10.0, (0.3, 1.8), true);
    let body = app.world_mut().spawn((who, Combatant::new(fighter), npc_fighters::NpcFighter::default())).id();
    hold(&mut app, body, "zorp_bow");
    let sheet = |app: &App| app.world().get::<Combatant>(body).unwrap().fighter.moveset;
    app.update();
    assert_eq!(sheet(&app), sword.key, "in the swing");
    app.world_mut().get_mut::<ActionCharacter>(body).unwrap().state.mov = sf_action::RuleKey::of("loco");
    app.update();
    assert_eq!(sheet(&app), zorp.key, "after it");
}
