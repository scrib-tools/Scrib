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

#[test]
fn the_shipped_classes_cover_every_weapon_type_with_the_sword_sheet() {
    let sheet = sf_combat::load(&mw_combat::SWORD_1H, &|_: &str| Some(1.0)).unwrap();
    let combat = PlayerCombat::new(Some(sheet.clone()), &PlayerClips::default(), &mw_combat::windows::WindowParams::default());
    let words: Vec<&str> = std::iter::once("none").chain(TYPES.map(defense::type_word)).collect();
    assert_eq!(words.iter().collect::<std::collections::BTreeSet<_>>(), WEAPON_TYPES.iter().collect(), "the file's words are the record types");
    assert!(words.iter().all(|w| combat.classes[combat.class_of(w)].sheet.key == sheet.key));
    assert!(combat.class_of("long_blade_1h") > 0 && combat.class_of("bow") == 0, "bows take the default row");
    assert!(combat.class_sheets().is_empty(), "no sheet besides the sword's");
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
