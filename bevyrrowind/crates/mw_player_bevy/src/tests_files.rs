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
    let files = PlayerFiles::from_vfs(&vfs_with(MemSource::new("empty-mod")));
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
    let files = PlayerFiles::from_vfs(&vfs);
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
    let files = PlayerFiles::from_vfs(&vfs);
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
    assert_eq!(slots_of(&PlayerFiles::from_vfs(&vfs)), ["loco.made_up"]);
}

/// Each broken file falls back alone; the mod's good ones stay, and the rule set still builds.
#[test]
fn a_mods_broken_files_fall_back_one_by_one() {
    let shipped = PlayerFiles::from_base();
    let good = shipped.tactics.clone() + "\n// made up";
    // Parses, but the set cannot be built from it.
    let id = sf_action::SEAT_RULES.split("id: \"").nth(1).and_then(|t| t.split('"').next()).expect("a rule id");
    let wrong_rule = sf_action::SEAT_RULES.replacen(&format!("id: \"{id}\""), "id: \"\"", 1);
    assert_ne!(wrong_rule, *sf_action::SEAT_RULES);
    let vfs = vfs_with(
        MemSource::new("made-up-mod")
            .with(sf_action::BASE_RULES_PATH, "(")
            .with(sf_action::TRAVERSAL_RULES_PATH, vec![0xff_u8, 0xfe, 0x00])
            .with(sf_action::SEAT_RULES_PATH, wrong_rule)
            .with(mw_combat::SWORD_1H_PATH, "cut o")
            .with(mw_combat::CREATURE_SHEET_PATH, "")
            .with(mw_graphs::first_person::FIRST_PERSON_PATH, "(")
            .with(mw_combat::weapon_classes::tactics_path("bow").as_str(), "(")
            .with(mw_combat::SWORD_1H_TACTICS_PATH, good.clone()),
    );
    let files = PlayerFiles::from_vfs(&vfs);
    assert_eq!(files.rules, shipped.rules);
    assert_eq!((&files.sword_1h, &files.creature_sheet, &files.first_person), (&shipped.sword_1h, &shipped.creature_sheet, &shipped.first_person));
    assert_eq!(files.tactics, good, "the mod's good file stays");
    assert_eq!(files.class_tactics, shipped.class_tactics, "a weapon class's broken tactics fall back too");
    assert!(rules_with(&files, &[], None).rules.get(RuleKey::of("loco")).is_some());
}

/// Files that never went through the check (a tool's own) do not stop the game either.
#[test]
fn rules_that_do_not_build_give_the_shipped_ones() {
    let mut files = PlayerFiles::from_base();
    files.rules[0] = "(".into();
    assert!(rules_with(&files, &[], None).rules.get(RuleKey::of("loco")).is_some());
}

/// The game's difficulty steps are a file (`docs/briefs/ui/first-fights.md`): the shipped ones get harder in order, a mod's file wins, and
/// its numbers reach what the fight reads; a broken one falls back.
#[test]
fn the_difficulty_steps_come_from_the_games_file() {
    use sf_combat::difficulty::{BUILTIN_PATH, DifficultyTable};
    use sf_combat_bevy::settings::CombatDifficulty;
    let shipped = PlayerFiles::from_vfs(&vfs_with(MemSource::new("empty-mod"))).difficulty;
    assert_eq!(shipped, mw_base::GAME.text(BUILTIN_PATH), "the game's file, not the framework's");
    let table = DifficultyTable::from_ron(&shipped).unwrap();
    let [story, normal, hard] = ["story", "normal", "hard"].map(|id| table.row(id).clone());
    assert_eq!([&story.id, &normal.id, &hard.id, &table.default], ["story", "normal", "hard", "normal"]);
    assert!(story.damage_to_player < normal.damage_to_player && normal.damage_to_player < hard.damage_to_player);
    assert!(story.tokens.0 <= normal.tokens.0 && normal.tokens.0 < hard.tokens.0);

    let one_step = r#"(default: "made_up", rows: [(id: "made_up", damage_to_player: 0.25)])"#;
    let files = PlayerFiles::from_vfs(&vfs_with(MemSource::new("made-up-mod").with(BUILTIN_PATH, one_step)));
    let mut app = bevy_app::App::new();
    crate::combat::load_difficulty(&mut app, &files.difficulty);
    let step = app.world().resource::<CombatDifficulty>().table.row("made_up").clone();
    assert_eq!((step.id.as_str(), step.damage_to_player.to_bits()), ("made_up", 0.25_f32.to_bits()));

    let broken = PlayerFiles::from_vfs(&vfs_with(MemSource::new("made-up-mod").with(BUILTIN_PATH, "(")));
    assert_eq!(broken.difficulty, shipped);
}

/// Wired, not only declared: a live `combat.assist.windup_rate` reaches what the options hand the fight.
#[test]
fn an_override_of_the_slower_windups_reaches_the_options_bridge() {
    use sf_combat_bevy::settings::CombatDifficulty;
    use sf_console_bevy::sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
    let mut app = bevy_app::App::new();
    app.add_plugins(TunablesPlugin).init_resource::<crate::combat::CombatTuning>().init_resource::<CombatDifficulty>();
    crate::combat::register_tunables(&mut app);
    app.add_systems(bevy_app::Update, crate::combat::read_tunables);
    app.update();
    let rate = |app: &bevy_app::App| app.world().resource::<CombatDifficulty>().assist.windup_rate;
    assert!((rate(&app) - 0.7).abs() < 1e-6, "as declared");
    app.world_mut().write_message(SetTunable::new("combat.assist.windup_rate", "0.55", SetBy::Console));
    app.update();
    app.update();
    assert!((rate(&app) - 0.55).abs() < 1e-6, "{}", rate(&app));
}
