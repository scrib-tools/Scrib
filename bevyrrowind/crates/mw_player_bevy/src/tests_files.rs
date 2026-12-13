//! Base content slice 4 (`bevyrrowind/docs/specs/base-content.md`): the sword sheet, the sparring schedule and the move rules
//! are read through the VFS, so a mod's layer over the base folders changes the sheet, the schedule and the rule set.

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
    assert_eq!((&files.sword_1h, &files.sparring, &files.rules), (&shipped.sword_1h, &shipped.sparring, &shipped.rules));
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

#[test]
fn a_mod_layer_changes_the_sparring_schedule() {
    let shipped = mw_combat::SPARRING.as_str();
    let reach = mw_combat::sparring(shipped).unwrap().reach;
    let line = shipped.lines().find(|l| l.trim_start().starts_with("reach:")).expect("a reach field");
    let modded = shipped.replacen(line, &line.replace(&format!("{reach:?}"), "9.5"), 1);
    let vfs = vfs_with(MemSource::new("made-up-mod").with(mw_combat::SPARRING_PATH, modded));
    let files = PlayerFiles::from_vfs(&vfs).unwrap();
    assert!((mw_combat::sparring(&files.sparring).unwrap().reach - 9.5).abs() < 1e-6);
    assert!((crate::dummy::SparringRules::parse(&files.sparring).0.unwrap().reach - 9.5).abs() < 1e-6);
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
