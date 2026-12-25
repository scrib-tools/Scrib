//! Records made in play, over made-up content.

use std::sync::Arc;

use bevy_app::App;
use bevy_ecs::message::Messages;
use bevy_ecs::system::RunSystemOnce;
use mw_boot_bevy::hot_reload::LiveRecords;
use mw_game_core::player::HOST_KEY;
use sf_effects_bevy::sf_effects::{EffectEvent, EffectOp, SourceClass, SourceTable};
use sf_effects_bevy::{EffectCommand, EffectMessage, Effects, SourceTableRes};
use sf_records::{RecordDb, RecordId};
use sf_rpg::Attrs;
use sf_stats_bevy::sf_stats::StatOwner;
use tes3::esp::{Alchemy, AlchemyData, AttributeId2, Effect, EffectId2, EffectRange, SkillId2, Spell, SpellData};

use crate::created::{CreateError, CreatedRecords, SPELL, get_or_create};
use crate::dialogue::Rpg;
use crate::effects::test_records::{self, HEAL_SPELL, RESTORE_HEALTH_POTION};
use crate::inventory::{ItemRecords, TakeKind};
use crate::inventory_ui::item_info;

pub(crate) fn brew(name: &str, value: u32) -> Alchemy {
    Alchemy {
        id: "the caller's own".into(),
        name: name.into(),
        mesh: "m\\flask.nif".into(),
        icon: "m\\flask.tga".into(),
        data: AlchemyData { weight: 0.5, value, ..AlchemyData::default() },
        ..Alchemy::default()
    }
}

fn app() -> (App, Arc<RecordDb>) {
    let db = test_records::db(&[]);
    let mut app = App::new();
    app.insert_resource(Rpg::new(db.clone()).unwrap());
    crate::inventory::add(&mut app, Some(db.clone()));
    (app, db)
}

fn make(app: &mut App, potion: &Alchemy) -> RecordId {
    get_or_create(app.world_mut(), "ALCH", "potion", potion).unwrap()
}

#[test]
fn the_same_potion_twice_is_one_record_and_one_stack() {
    let (mut app, _) = app();
    let (a, b) = (make(&mut app, &brew("Tonic", 9)), make(&mut app, &Alchemy { id: "another".into(), ..brew("Tonic", 9) }));
    assert_eq!((a.as_str(), &a), ("save:potion.0", &b), "the value's own id does not count");
    let mut rpg = app.world_mut().resource_mut::<Rpg>();
    for id in [a, b] {
        rpg.state.pc.loadout.add(id, 1, Attrs::new()).unwrap();
    }
    assert_eq!(rpg.state.pc.loadout.inventory().stacks().iter().map(|s| s.count).collect::<Vec<_>>(), [2]);
}

#[test]
fn another_name_is_another_record() {
    let (mut app, _) = app();
    let ids = [make(&mut app, &brew("Tonic", 9)), make(&mut app, &brew("Bitter tonic", 9)), make(&mut app, &brew("Tonic", 10))];
    assert_eq!(ids.each_ref().map(RecordId::as_str), ["save:potion.0", "save:potion.1", "save:potion.2"]);
}

#[test]
fn a_content_potion_is_never_reused() {
    let (mut app, db) = app();
    let content = RecordId::new(RESTORE_HEALTH_POTION);
    let before = db.get::<Alchemy>(&content).unwrap().clone();
    let id = make(&mut app, &before);
    assert_ne!(id, content);
    assert_eq!((db.get::<Alchemy>(&content), db.get::<Alchemy>(&id)), (Some(&before), None), "the shared content is as it was");
    // Content that sits on the next id keeps it: that id is passed over.
    let mut more = RecordDb::over(db);
    let src = more.add_source("mod", &[]);
    more.define(src, RecordId::new("save:potion.0"), brew("A mod's", 1)).unwrap();
    app.insert_resource(CreatedRecords::new(Arc::new(more)));
    assert_eq!(make(&mut app, &brew("Tonic", 9)).as_str(), "save:potion.1");
}

#[test]
fn a_created_potion_shows_its_name_weight_value_and_picture() {
    let (mut app, _) = app();
    let id = make(&mut app, &brew("Tonic", 9));
    let records = app.world().resource::<ItemRecords>();
    let info = item_info(&records.0, &id);
    assert_eq!((info.name.as_str(), info.weight, info.value), ("Tonic", 0.5, 9));
    assert_eq!(info.icon.as_deref(), Some("sf_ui_content://icons/m/flask.dds"));
    assert_eq!(crate::item_pictures::model(&records.0, &id).as_deref(), mw_world::source::resolve_base(&records.0, id.as_str()).unwrap().model.as_deref());
    assert_eq!(records.kind(&id), Some(TakeKind::Item), "it can be picked up");
    assert!(app.world().resource::<Rpg>().records().get::<Alchemy>(&id).is_some(), "the trade's records have it");
}

/// A made sword in the player's hand is what a fight and a bash read; after a load without it neither has it.
#[test]
fn a_made_sword_in_the_hand_is_in_the_fight_until_a_load_takes_it() {
    use mw_player_bevy::defense::{DefenseRecords, weapon_stats};
    use tes3::esp::{Weapon, WeaponData, WeaponType};
    let mut db = RecordDb::over(test_records::db(&[]));
    db.register::<Weapon>("WEAP").unwrap();
    db.add_serde_codec::<Weapon>("WEAP").unwrap();
    let db = Arc::new(db);
    let mut app = App::new();
    app.insert_resource(Rpg::new(db.clone()).unwrap());
    crate::inventory::add(&mut app, Some(db.clone()));
    app.insert_resource(DefenseRecords::new(db.clone(), mw_actors::equip::EquipRules::from_db(&db), 1.0));
    let data = WeaponData { weapon_type: WeaponType::LongBladeOneHand, chop_max: 21, health: 50, ..WeaponData::default() };
    let id = get_or_create(app.world_mut(), "WEAP", "sword", &Weapon { data, ..Weapon::default() }).unwrap();
    let rules = mw_rpg::MwEquipRules::from_records(&app.world().resource::<ItemRecords>().0);
    let mut rpg = app.world_mut().resource_mut::<Rpg>();
    let stack = rpg.state.pc.loadout.add(id.clone(), 1, Attrs::new()).unwrap();
    rules.equip(&mut rpg.state.pc.loadout, stack).unwrap();
    let seen = |app: &App| {
        let rpg = app.world().resource::<Rpg>();
        let fight = app.world().resource::<DefenseRecords>().db().get::<Weapon>(&id).map(|w| weapon_stats(w).ranges[0].1);
        (fight, crate::bash::held_weapon(&rpg.state.pc, rpg.records()).map(|w| w.best_max))
    };
    assert_eq!(seen(&app), (Some(21.0), Some(21.0)));
    crate::created::replace(app.world_mut(), sf_save_bevy::sections::RecordOverlay::default());
    assert_eq!(seen(&app), (None, None));
}

/// Nothing is left behind by a value that can't be kept, and no id by a run without records.
#[test]
fn a_record_that_cannot_be_stored_is_refused() {
    let (mut app, _) = app();
    let made = |app: &App| app.world().resource::<CreatedRecords>().overlay().created.len();
    for (kind, potion) in [("NOPE", brew("Tonic", 9)), ("WEAP", brew("Tonic", 9)), ("ALCH", Alchemy { data: AlchemyData { weight: f32::NAN, ..AlchemyData::default() }, ..brew("Tonic", 9) })] {
        let refused = get_or_create(app.world_mut(), kind, "potion", &potion);
        assert!(matches!(refused, Err(CreateError::Value(_))), "{kind}: {refused:?}");
        assert_eq!(made(&app), 0);
    }
    assert_eq!(get_or_create(App::new().world_mut(), "ALCH", "potion", &brew("Tonic", 9)), Err(CreateError::NoRecords));
}

/// A saved record file (dev builds) swaps the screens' records: the created ones go over the new content.
#[test]
fn a_reloaded_content_keeps_the_created_records() {
    let (mut app, db) = app();
    let id = make(&mut app, &brew("Tonic", 9));
    app.insert_resource(LiveRecords(db));
    app.update();
    assert!(app.world().resource::<LiveRecords>().0.get::<Alchemy>(&id).is_some());
    let second = make(&mut app, &brew("Second", 9));
    assert!(app.world().resource::<LiveRecords>().0.get::<Alchemy>(&second).is_some());
}

/// A record file saved in the same frame as a brew, before `follow_reload` saw it: the new content stays.
#[test]
fn a_record_made_right_after_a_reload_keeps_the_new_content() {
    let (mut app, db) = app();
    let content = |name: &str| {
        let mut db = RecordDb::over(db.clone());
        let src = db.add_source("file", &[]);
        db.define(src, RecordId::new("p_file"), brew(name, 1)).unwrap();
        LiveRecords(Arc::new(db))
    };
    let named = |app: &App, id: &str| app.world().resource::<LiveRecords>().0.get::<Alchemy>(&RecordId::new(id)).map(|p| p.name.clone());
    app.insert_resource(content("Old"));
    app.update();
    for name in ["New", "Newer"] {
        app.insert_resource(content(name));
        let id = make(&mut app, &brew(name, 9));
        assert_eq!((named(&app, "p_file").as_deref(), named(&app, id.as_str()).as_deref()), (Some(name), Some(name)));
        app.update();
        assert_eq!((named(&app, "p_file").as_deref(), named(&app, id.as_str()).as_deref()), (Some(name), Some(name)));
    }
}

/// The saved layout of a potion is the `tes3` crate's `Alchemy`. Saves hold it, so it may not change unseen: a field the
/// crate adds has no default there, and every potion of an older save would be left out
/// ([`a_potion_without_a_field_of_today_is_left_out`]). When this fails after an update of the crate: raise
/// `RECORDS_VERSION`, give `sf_save_bevy::sections::records` a migration step that brings the old layout over, and
/// only then change the text here.
#[test]
fn the_saved_layout_of_a_potion_is_pinned() {
    let (mut app, _) = app();
    let effect = Effect { magic_effect: EffectId2::DrainSkill, skill: SkillId2::Alchemy, attribute: AttributeId2::Luck, range: EffectRange::OnSelf, area: 1, duration: 2, min_magnitude: 3, max_magnitude: 4 };
    make(&mut app, &Alchemy { script: "s".into(), effects: vec![effect], ..brew("Tonic", 9) });
    let value = &app.world().resource::<CreatedRecords>().overlay().created[0].value;
    assert_eq!(format!("{value:?}"), POTION_LAYOUT);
}

const POTION_LAYOUT: &str = concat!(
    r#"Struct([("flags", String("")), ("id", String("")), ("name", String("Tonic")), ("script", String("s")), "#,
    r#"("mesh", String("m\\flask.nif")), ("icon", String("m\\flask.tga")), ("effects", Seq([Struct(["#,
    r#"("magic_effect", Enum { variant: "DrainSkill", payload: None }), ("skill", Enum { variant: "Alchemy", payload: None }), "#,
    r#"("attribute", Enum { variant: "Luck", payload: None }), ("range", Enum { variant: "OnSelf", payload: None }), "#,
    r#"("area", U64(1)), ("duration", U64(2)), ("min_magnitude", U64(3)), ("max_magnitude", U64(4))])])), "#,
    r#"("data", Struct([("weight", F64(0.5)), ("value", U64(9)), ("flags", String(""))]))])"#,
);

/// What the pinned layout is there for: no field of the record has a default, and one too many is ignored.
#[test]
fn a_potion_without_a_field_of_today_is_left_out() {
    use sf_save_bevy::sections::SavedValue;
    type Fields = Vec<(String, SavedValue)>;
    let (mut app, _) = app();
    let id = make(&mut app, &brew("Tonic", 9));
    let whole = app.world().resource::<CreatedRecords>().overlay().clone();
    let mut load = |edit: &dyn Fn(&mut Fields)| {
        let mut overlay = whole.clone();
        let SavedValue::Struct(fields) = &mut overlay.created[0].value else { panic!("a struct") };
        edit(fields);
        crate::created::replace(app.world_mut(), overlay.clone());
        assert_eq!(*app.world().resource::<CreatedRecords>().overlay(), overlay, "the save's entry is kept either way");
        app.world().resource::<ItemRecords>().0.get::<Alchemy>(&id).map(|p| p.name.clone())
    };
    assert_eq!(load(&|_| {}).as_deref(), Some("Tonic"));
    assert_eq!(load(&|f| f.push(("of_tomorrow".into(), SavedValue::I64(1)))).as_deref(), Some("Tonic"));
    assert_eq!(load(&|f| f.retain(|(name, _)| name != "script")), None);
}

/// The whole layer is built again for each new record: what the 500th costs.
#[test]
#[ignore = "measurement: the time of one more created record"]
fn time_one_more_record() {
    let (mut app, _) = app();
    for n in 0..500 {
        make(&mut app, &brew("Tonic", n));
    }
    let start = std::time::Instant::now();
    make(&mut app, &brew("Tonic", 500));
    println!("one more over 500: {:?}", start.elapsed());
}

// ---- spells

/// On self: Restore Health `magnitude` for a second, for 3 magicka.
fn mercy(name: &str, magnitude: u32) -> Spell {
    let effect = Effect {
        magic_effect: EffectId2::RestoreHealth,
        skill: SkillId2::None,
        attribute: AttributeId2::None,
        range: EffectRange::OnSelf,
        area: 0,
        duration: 1,
        min_magnitude: magnitude,
        max_magnitude: magnitude,
    };
    Spell { id: "the caller's own".into(), name: name.into(), effects: vec![effect], data: SpellData { cost: 3, ..SpellData::default() }, ..Spell::default() }
}

/// The player with the real effects layer.
fn magic_app() -> App {
    use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
    let db = test_records::spell_db(&[]);
    let mut app = App::new();
    app.add_plugins(TimePlugin)
        .insert_resource(TimeUpdateStrategy::ManualDuration(std::time::Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(Time::<Fixed>::from_hz(60.0));
    app.insert_resource(Rpg::new(db.clone()).unwrap());
    crate::inventory::add(&mut app, Some(db.clone()));
    crate::stats::add(&mut app, Some(db));
    app.update();
    app
}

fn make_spell(app: &mut App, spell: &Spell) -> RecordId {
    get_or_create(app.world_mut(), SPELL, "spell", spell).unwrap()
}

fn sources(app: &App) -> Arc<SourceTable> {
    app.world().resource::<SourceTableRes>().0.clone()
}

/// Learns `spell`; whether the player knows it then.
fn learn(app: &mut App, spell: &RecordId) -> bool {
    let op = EffectOp::Learn { source: spell.clone() };
    app.world_mut().write_message(EffectCommand::new(StatOwner::Player(HOST_KEY), vec![op]));
    (0..3).for_each(|_| app.update());
    app.world_mut().query::<&Effects>().single(app.world()).unwrap().book.knows(spell)
}

#[test]
fn a_made_spell_is_a_source_under_its_save_id() {
    let mut app = magic_app();
    let content = sources(&app);
    let id = make_spell(&mut app, &mercy("Small Mercy", 4));
    assert_eq!(id.as_str(), "save:spell.0");
    let now = sources(&app);
    let made = now.get(&id).expect("a source");
    assert_eq!((&made.id, made.class, made.cost, made.effects[0].magnitude), (&id, SourceClass::Cast, Some(3.0), (4.0, 4.0)));
    assert_eq!(now.len(), content.len() + 1, "and the content's own");
    assert!(content.defs().iter().all(|d| now.get(&d.id) == Some(d)));
    // An item made in play is none.
    make(&mut app, &brew("Tonic", 9));
    assert_eq!(sources(&app).len(), content.len() + 1);
}

#[test]
#[allow(clippy::float_cmp, reason = "whole numbers, read back")]
fn two_made_spells_do_not_collide() {
    let mut app = magic_app();
    let ids = [make_spell(&mut app, &mercy("Small Mercy", 4)), make_spell(&mut app, &mercy("Great Mercy", 40))];
    assert_ne!(ids[0], ids[1]);
    let now = sources(&app);
    assert_eq!(ids.each_ref().map(|id| now.get(id).unwrap().effects[0].magnitude.0), [4.0, 40.0]);
    assert_eq!(make_spell(&mut app, &mercy("Small Mercy", 4)), ids[0], "the same spell again is the same record");
    assert_eq!(sources(&app).len(), now.len());
}

#[test]
fn a_made_spell_can_be_learned_and_cast() {
    let mut app = magic_app();
    let id = make_spell(&mut app, &mercy("Small Mercy", 4));
    assert!(learn(&mut app, &id));
    let mut seen = app.world_mut().resource_mut::<Messages<EffectMessage>>().get_cursor_current();
    app.world_mut().write_message(crate::cast::CastRequest { player: sf_rpg::PlayerId::HOST, source: id.clone(), target: None });
    let mut cast = false;
    for _ in 0..3 {
        app.update();
        let events = app.world().resource::<Messages<EffectMessage>>();
        cast |= seen.read(events).any(|m| matches!(&m.0, EffectEvent::CastSucceeded { source, .. } if *source == id));
    }
    assert!(cast);
}

/// On the HUD after a switch, and in the magic window.
#[test]
fn a_made_spell_is_called_by_its_name() {
    let mut app = magic_app();
    let en: sf_ui::LanguageIdentifier = "en".parse().unwrap();
    let words = sf_ui::L10nSource { mod_id: "made-up".into(), locale: en.clone(), path: "words.ftl".into(), text: "spell-readied = Ready: { $name }".into() };
    app.insert_resource(sf_ui_bevy::UiLocalizer(sf_ui::Localizer::build(&[en], &[words], false).0));
    let id = make_spell(&mut app, &mercy("Small Mercy", 4));
    learn(&mut app, &id);
    app.world_mut().write_message(crate::cast::readied::PickSpell(id.clone()));
    app.update();
    let spell = id.clone();
    let name = move |texts: crate::magic_window::SpellTexts| texts.page().unwrap().name(&spell);
    assert_eq!(app.world_mut().run_system_once(name).unwrap(), "Small Mercy");
    let marks = &app.world().resource::<sf_ui_screens::HudMarks>().0;
    assert!(marks.values().any(|m| m.contains("Small Mercy")) && marks.values().all(|m| !m.contains("save:")), "{marks:?}");
}

#[test]
fn loading_a_game_without_it_forgets_the_source() {
    let mut app = magic_app();
    let content = sources(&app);
    let id = make_spell(&mut app, &mercy("Small Mercy", 4));
    let saved = app.world().resource::<CreatedRecords>().overlay().clone();
    crate::created::replace(app.world_mut(), sf_save_bevy::sections::RecordOverlay::default());
    assert_eq!(sources(&app).get(&id), None);
    assert!(Arc::ptr_eq(&sources(&app), &content));
    assert!(!learn(&mut app, &id));
    crate::created::replace(app.world_mut(), saved);
    assert!(sources(&app).get(&id).is_some() && learn(&mut app, &id));
}

/// A mod that brings a spell under the id of one in the save: the player's stays what was made (as the bag's potion does).
#[test]
fn content_with_the_id_of_a_made_spell_does_not_replace_it() {
    let mut app = magic_app();
    let id = RecordId::new(HEAL_SPELL);
    let count = sources(&app).len();
    crate::effects::show_made_spells(app.world_mut(), &[(id.clone(), mercy("Small Mercy", 4))], Vec::new());
    assert_eq!((sources(&app).len(), sources(&app).get(&id).unwrap().cost), (count, Some(3.0)));
}

/// As [`the_saved_layout_of_a_potion_is_pinned`]: a made spell of an old save reads as long as this stands.
#[test]
fn the_saved_layout_of_a_spell_is_pinned() {
    let (mut app, _) = app();
    let mut spell = mercy("Small Mercy", 4);
    spell.effects[0] = Effect { magic_effect: EffectId2::DrainSkill, skill: SkillId2::Alchemy, attribute: AttributeId2::Luck, range: EffectRange::OnTarget, area: 1, duration: 2, min_magnitude: 3, max_magnitude: 4 };
    make_spell(&mut app, &spell);
    let value = &app.world().resource::<CreatedRecords>().overlay().created[0].value;
    assert_eq!(format!("{value:?}"), SPELL_LAYOUT);
}

const SPELL_LAYOUT: &str = concat!(
    r#"Struct([("flags", String("")), ("id", String("")), ("name", String("Small Mercy")), ("effects", Seq([Struct(["#,
    r#"("magic_effect", Enum { variant: "DrainSkill", payload: None }), ("skill", Enum { variant: "Alchemy", payload: None }), "#,
    r#"("attribute", Enum { variant: "Luck", payload: None }), ("range", Enum { variant: "OnTarget", payload: None }), "#,
    r#"("area", U64(1)), ("duration", U64(2)), ("min_magnitude", U64(3)), ("max_magnitude", U64(4))])])), "#,
    r#"("data", Struct([("spell_type", Enum { variant: "Spell", payload: None }), ("cost", U64(3)), ("flags", String(""))]))])"#,
);

/// A class through the save's form: every field, the lists of skills and attributes too.
#[test]
fn a_class_made_in_play_reads_back_as_it_was_made() {
    use tes3::esp::{AttributeId, Class, ClassData, ClassFlags, SkillId, Specialization};

    let (mut app, db) = app();
    let mut class = Class { name: "Pebble Counter".into(), description: "Counts\nand counts.".into(), ..Class::default() };
    class.data = ClassData {
        attribute1: AttributeId::Luck,
        attribute2: AttributeId::Strength,
        specialization: Specialization::Magic,
        major1: SkillId::HandToHand,
        major5: SkillId::Block,
        minor1: SkillId::Mysticism,
        minor5: SkillId::Axe,
        flags: ClassFlags::PLAYABLE,
        ..ClassData::default()
    };
    let id = get_or_create(app.world_mut(), "CLAS", "class", &class).unwrap();
    assert_eq!(get_or_create(app.world_mut(), "CLAS", "class", &class).unwrap(), id, "the same again is the same");
    let shown = app.world().resource::<Rpg>().records().get::<Class>(&id).cloned();
    assert_eq!(shown, Some(Class { id: id.as_str().into(), ..class.clone() }));
    // The bytes of a save, in a game started again.
    let bytes = sf_save_bevy::sf_save::encode(app.world().resource::<CreatedRecords>().overlay());
    let overlay = sf_save_bevy::sf_save::decode(&bytes).expect("reads");
    let mut later = App::new();
    later.insert_resource(Rpg::new(db.clone()).unwrap());
    crate::inventory::add(&mut later, Some(db));
    crate::created::replace(later.world_mut(), overlay);
    assert_eq!(later.world().resource::<Rpg>().records().get::<Class>(&id), shown.as_ref());
}

/// The player takes a class of their own: before that nobody but the preview sees it, after it the numbers and the talk do.
#[test]
fn the_player_becomes_a_character_with_a_class_of_their_own() {
    use crate::chargen::PlayerIdentity;
    use crate::chargen_made::{DRAFT, become_new, with_class};
    use crate::stats::MwStats;
    use tes3::esp::{AttributeId, Class, ClassData, SkillId, Specialization};

    let db = test_records::people_db();
    let mut app = App::new();
    app.insert_resource(Rpg::new(db.clone()).unwrap());
    crate::inventory::add(&mut app, Some(db.clone()));
    crate::stats::add(&mut app, Some(db));
    let data = ClassData {
        attribute1: AttributeId::Luck,
        specialization: Specialization::Magic,
        major1: SkillId::HandToHand,
        minor1: SkillId::Mysticism,
        ..ClassData::default()
    };
    let class = Class { name: "Pebble Counter".into(), data, ..Class::default() };
    let who = PlayerIdentity { name: "Made Up".into(), race: RecordId::new(test_records::CASTER_RACE), class: RecordId::new(DRAFT), ..PlayerIdentity::default() };
    let stats = app.world().resource::<MwStats>().clone();
    let draft = with_class(&stats, &class);
    let (sheet, _) = crate::stats::preview(app.world_mut(), &draft, &who).expect("a sheet to show");
    let base = |key: &str| sheet.view(&stats.table.table).base(stats.table.table.find(key).unwrap());
    // 5 and the race's +7, major +25; 5, minor +10; 5. A favoured attribute +10.
    assert_eq!([base("handtohand"), base("mysticism"), base("armorer")].map(f32::to_bits), [37.0, 15.0, 5.0].map(f32::to_bits));
    assert_eq!((base("luck") - base("speed")).to_bits(), 10.0_f32.to_bits());
    assert_eq!(app.world().resource::<CreatedRecords>().overlay().created.len(), 0, "a look makes nothing");
    assert!(become_new(app.world_mut(), HOST_KEY, who.clone(), None).is_err(), "no class to make: nobody changes");

    become_new(app.world_mut(), HOST_KEY, who, Some(&class)).unwrap();
    let identity = app.world().resource::<PlayerIdentity>().clone();
    let mut rpg = app.world_mut().resource_mut::<Rpg>();
    rpg.set_player_identity(Some(&identity));
    assert_eq!((rpg.player().class_name.as_str(), rpg.player().class.as_ref()), ("Pebble Counter", Some(&identity.class)));
    let saved = crate::stats::player_sheet_save(app.world(), HOST_KEY).unwrap();
    assert_eq!(saved, sheet.sheet.to_save(&stats.table.table), "the numbers shown are the numbers had");
}

/// Two games, each with a class of the player's own under the same id: the people know the class of the game that is played.
#[test]
fn the_talk_knows_the_class_of_this_game() {
    use crate::chargen::{PlayerIdentity, show_identity};
    use crate::chargen_made::{DRAFT, become_new};
    use tes3::esp::Class;

    let db = test_records::people_db();
    let mut app = App::new();
    app.insert_resource(Rpg::new(db.clone()).unwrap());
    crate::inventory::add(&mut app, Some(db.clone()));
    crate::stats::add(&mut app, Some(db));
    app.add_systems(bevy_app::Update, show_identity);
    let who = PlayerIdentity { name: "Made Up".into(), race: RecordId::new(test_records::CASTER_RACE), class: RecordId::new(DRAFT), ..PlayerIdentity::default() };
    let mut play = |class: &str| {
        // As a new game's baseline: no made records, and the quick start's identity until the character is taken.
        crate::created::replace(app.world_mut(), sf_save_bevy::sections::RecordOverlay::default());
        app.insert_resource(PlayerIdentity { name: "Quick".into(), ..who.clone() });
        become_new(app.world_mut(), HOST_KEY, who.clone(), Some(&Class { name: class.into(), ..Class::default() })).unwrap();
        app.update();
        let world = app.world();
        let overlay = world.resource::<CreatedRecords>().overlay().clone();
        assert_eq!(world.resource::<Rpg>().player().name, "Made Up");
        (world.resource::<PlayerIdentity>().clone(), world.resource::<Rpg>().player().class_name.clone(), overlay)
    };
    let (first, alpha, saved) = play("Alpha");
    let (second, beta, _) = play("Beta");
    assert_eq!(first, second, "the same id again");
    assert_eq!([alpha, beta], ["Alpha", "Beta"]);
    // A load of the first game.
    crate::created::replace(app.world_mut(), saved);
    app.update();
    assert_eq!(app.world().resource::<Rpg>().player().class_name, "Alpha");
}
