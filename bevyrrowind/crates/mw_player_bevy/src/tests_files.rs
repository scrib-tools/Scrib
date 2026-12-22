//! Base content slice 4 (`bevyrrowind/docs/specs/base-content.md`): the sword sheet, its NPC tactics and the move rules
//! are read through the VFS, so a mod's layer over the base folders changes the sheet, the tactics and the rule set.

use sf_action::RuleKey;
use sf_vfs::{DirSource, MemSource, Vfs};

use crate::{PlayerFiles, rules_with};

/// The base folders as the builtin mod mounts them, then a made-up mod's layer `with` over them.
fn vfs_with(mod_layer: MemSource) -> Vfs {
    let (framework, game) = (sf_base::FRAMEWORK.dir().unwrap(), mw_base::GAME.dir().unwrap());
    Vfs::builder()
        .mount(DirSource::scan("base:framework", framework).unwrap())
        .mount(DirSource::scan("base:game", game).unwrap())
        .mount(mod_layer)
        .build()
}

#[test]
fn without_a_mod_the_vfs_serves_the_shipped_files() {
    let files = PlayerFiles::from_vfs(&vfs_with(MemSource::new("empty-mod"))).expect("the base files are there");
    let shipped = PlayerFiles::from_base();
    assert_eq!((&files.sword_1h, &files.tactics, &files.rules), (&shipped.sword_1h, &shipped.tactics, &shipped.rules));
    assert!(!files.creature_sheet.is_empty(), "the creature template is served");
    assert_eq!(files.class_tactics, shipped.class_tactics);
    assert!(files.class_tactics.contains_key("bow") && files.class_tactics.keys().all(|k| files.movesets.contains_key(k)));
    assert_eq!((&files.creature_sheet, &files.creature_tactics), (&shipped.creature_sheet, &shipped.creature_tactics));
}

#[test]
fn a_mod_layer_changes_one_attacks_field_and_the_compiled_sheet() {
    let shipped = mw_combat::SWORD_1H.as_str();
    assert!(shipped.contains("stamina: 12.0"));
    let modded = shipped.replacen("stamina: 12.0", "stamina: 77.0", 1);
    let vfs = vfs_with(MemSource::new("made-up-mod").with(mw_combat::SWORD_1H_PATH, modded));
    let files = PlayerFiles::from_vfs(&vfs).unwrap();
    let hit_stamina = |text: &str| mw_combat::parse_sheet(text).unwrap().moves.values().flat_map(|m| m.hits.iter().map(|h| h.stamina)).collect::<Vec<_>>();
    let (base, layered) = (hit_stamina(shipped), hit_stamina(&files.sword_1h));
    assert_eq!(base.len(), layered.len());
    assert_eq!(base.iter().zip(&layered).filter(|(a, b)| (**a - **b).abs() > 1e-6).count(), 1, "exactly the one field changed");
    assert!(layered.contains(&77.0));
    let len = |_: &str| Some(1.0);
    assert!(sf_combat::load(&files.sword_1h, &len).is_ok(), "the layered sheet compiles");
}

/// A mod's tactics file wins, and the game's combat plugin loads it into the fighters' book (C6e).
#[test]
fn a_mod_layer_changes_the_sword_tactics() {
    let shipped = mw_combat::SWORD_1H_TACTICS.as_str();
    let line = shipped.lines().find(|l| l.trim_start().starts_with("skill:")).expect("a skill field");
    let modded = shipped.replacen(line, "    skill: 0.9,", 1);
    let vfs = vfs_with(MemSource::new("made-up-mod").with(mw_combat::SWORD_1H_TACTICS_PATH, modded));
    let files = PlayerFiles::from_vfs(&vfs).unwrap();
    let sheet = sf_combat::load(&files.sword_1h, &|_: &str| Some(1.0)).unwrap();
    let mut app = bevy_app::App::new();
    crate::combat::load_npc_tactics(&mut app, &sheet, mw_combat::SWORD_1H_TACTICS_PATH, &files.tactics);
    let book = app.world().resource::<sf_combat_bevy::npc::TacticsBook>();
    assert_eq!(book.tables.get(&sheet.key).map(|t| t.tactics.skill), Some(Some(0.9)));
}

#[test]
fn a_mod_layer_changes_one_rule_of_the_rule_set() {
    let shipped = sf_action::BASE_RULES.as_str();
    assert!(shipped.contains("slots: [\"loco.move\"]"));
    let modded = shipped.replacen("slots: [\"loco.move\"]", "slots: [\"loco.made_up\"]", 1);
    let vfs = vfs_with(MemSource::new("made-up-mod").with(sf_action::BASE_RULES_PATH, modded));
    let slots_of = |files: &PlayerFiles| rules_with(files, &[], None).rules.get(RuleKey::of("loco")).unwrap().rule.slots.clone();
    assert_eq!(slots_of(&PlayerFiles::from_base()), ["loco.move"]);
    assert_eq!(slots_of(&PlayerFiles::from_vfs(&vfs).unwrap()), ["loco.made_up"]);
}
