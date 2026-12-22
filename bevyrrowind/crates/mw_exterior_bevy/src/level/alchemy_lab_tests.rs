//! The brewing room's reach (`levels/alchemy.ron`, scene `level-alchemy`, check AL-1): the level and its panel load, the
//! scene switches brewing on, so the bag offers "Mix" on the pack's mortar; over a real install its ids are what the
//! check needs.
use bevy::prelude::*;
use mw_game_core::player::PlayerBody;
use mw_rpg_bevy::dialogue::Rpg;
use sf_records::{RecordDb, RecordFormat, RecordId};
use sf_tunables_bevy::overrides::{apply_overrides, parse_set};
use sf_tunables_bevy::{SetBy, Value};
use tes3::esp::{Apparatus, ApparatusType, Ingredient};

const LEVEL: &str = "alchemy";
const SWITCH: &str = "alchemy.enabled";

fn level() -> sf_level::Level {
    crate::level::find(LEVEL).expect("the brewing room loads").1
}

/// What the `--set` of `scene`'s entry in `scenes.ron` makes of `switch` over the game's catalog, where it is off; the
/// entry opens `level` for `check`.
pub(super) fn on_in_the_scene(scene: &str, level: &str, check: &str, switch: &str) -> bool {
    let registry = mw_base::GAME.text("scenes.ron");
    let entry = registry.split_once(&format!("name: \"{scene}\"")).expect("the scene").1;
    let entry = &entry[..entry.find("\n        ),").expect("the entry's end")];
    assert!(entry.contains(&format!("level: \"{level}\"")) && entry.contains(&format!("checks: [\"{check}\"]")), "{entry}");
    let set = entry.split_once("\"--set\", \"").expect("a set").1;
    let set = parse_set(&set[..set.find('"').expect("its end")]).expect("a set");
    let mut store = mw_devtools_bevy::perf::tunables::catalog_store().expect("the catalog");
    let value = |store: &sf_tunables_bevy::sf_tunables::Tunables| store.get(store.id(switch).expect("in the catalog")).clone();
    assert_eq!(value(&store), Value::Bool(false), "off in the game until the owner has seen it");
    let refused = apply_overrides(&mut store, &[set], SetBy::CommandLine, Some("--set"));
    assert!(refused.is_empty(), "{refused:?}");
    value(&store) == Value::Bool(true)
}

#[test]
fn the_brewing_room_loads_and_its_mortar_offers_mix() {
    let level = level();
    assert!(level.player_items.iter().any(|(item, _)| item.contains("mortar")), "a mortar in the bag");
    assert!(level.player_items.iter().filter(|(_, count)| *count >= 5).count() >= 2, "enough to brew several");
    let kit = crate::level::kit::find(LEVEL).expect("the kit parses").expect("the level has a kit");
    assert_eq!(kit.tunables().collect::<Vec<_>>(), [SWITCH]);
    assert_eq!(kit.checks.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["AL-1"]);

    let mut db = RecordDb::new();
    sf_ui_inventory::register_kinds(&mut db).unwrap();
    let src = db.add_source("base", &[]);
    // Its patches of the framework's rows find nothing here; the rows it defines are read.
    let _ = sf_records::apply_record_file(&mut db, src, &mw_base::GAME.text("records/inventory.ron"), RecordFormat::Ron).unwrap();
    let mut data = sf_ui_inventory::InventoryData::from_db(&db);
    let on = on_in_the_scene("level-alchemy", LEVEL, "AL-1", SWITCH);
    data.offer(|name| on && name == SWITCH);
    let tools = &data.categories.iter().find(|(id, _)| id.as_str() == "apparatus").expect("the tools' row").1;
    assert_eq!(tools.verbs.iter().map(|v| v.label.as_str()).collect::<Vec<_>>(), ["inventory-verb-mix"]);
}

/// Any level's `player_items` are in the pack once the player stands there, once.
#[test]
fn the_levels_items_go_into_the_pack_once() {
    let level = level();
    let mut app = App::new();
    super::add(&mut app, &level);
    app.insert_resource(Rpg::new(mw_rpg_bevy::effects::test_records::db(&[])).expect("rpg host"));
    let bag = |app: &App| -> Vec<(String, u32)> {
        app.world().resource::<Rpg>().state.pc.loadout.inventory().stacks().iter().map(|s| (s.item.as_str().to_owned(), s.count)).collect()
    };
    app.update();
    assert!(bag(&app).is_empty(), "no player yet");
    app.world_mut().spawn(PlayerBody);
    app.update();
    app.update();
    assert_eq!(bag(&app), level.player_items);
}

/// An ingredient's effects, each with its skill or attribute where it works on one (elsewhere those bytes are noise).
fn effects(i: &Ingredient) -> Vec<String> {
    let d = &i.data;
    let on = |n: usize, e: &str| match (e.ends_with("Attribute"), e.ends_with("Skill")) {
        (true, _) => format!("{:?}", d.attributes[n]),
        (_, true) => format!("{:?}", d.skills[n]),
        _ => String::new(),
    };
    (0..d.effects.len()).map(|n| (n, format!("{:?}", d.effects[n]))).filter(|(_, e)| e != "None").map(|(n, e)| format!("{e} {}", on(n, &e))).collect()
}

/// Over the real install: a mortar, a better and a worse tool of another kind, ingredients that go together, one that goes
/// with none; prints the player record's Alchemy (the check says a weak brewer fails often).
#[test]
#[ignore = "needs a Morrowind install; proves what check AL-1 asks for is in the bag"]
fn real_install_the_pack_brews() {
    let db = &mw_testkit::vanilla().expect("a Morrowind install").db;
    let level = level();
    let (mut tools, mut ingredients) = (Vec::new(), Vec::new());
    for (item, _) in &level.player_items {
        let id = RecordId::new(item);
        if let Some(tool) = db.get::<Apparatus>(&id) {
            tools.push((tool.data.apparatus_type, tool.data.quality));
        } else {
            ingredients.push((item, effects(db.get::<Ingredient>(&id).unwrap_or_else(|| panic!("{item} is no tool and no ingredient")))));
        }
    }
    assert!(tools.iter().any(|(kind, _)| *kind == ApparatusType::MortarAndPestle), "{tools:?}");
    assert!(tools.iter().any(|a| tools.iter().any(|b| a.0 == b.0 && a.1 < b.1)), "a better and a worse of a kind: {tools:?}");
    let partners = |n: usize| ingredients.iter().enumerate().filter(|(m, (_, e))| *m != n && e.iter().any(|x| ingredients[n].1.contains(x))).count();
    let counts: Vec<_> = (0..ingredients.len()).map(|n| (ingredients[n].0, partners(n))).collect();
    println!("partners: {counts:?}");
    assert_eq!(counts.iter().filter(|(_, n)| *n == 0).count(), 1, "one goes with none: {counts:?}");
    assert!(counts.iter().filter(|(_, n)| *n >= 2).count() >= 3, "{counts:?}");
    let player = db.get::<tes3::esp::Npc>(&RecordId::new("player")).expect("the player record");
    println!("the player record: {:?}", player.data.stats);
}
