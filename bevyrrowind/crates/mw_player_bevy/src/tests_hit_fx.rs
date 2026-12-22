//! What a landed blow asks to be drawn (`hit_feel::show_hits`), headless, through the game's fight: a player's swing on an NPC
//! fighter with the shipped hit feel rows, and rows of a saved file under made-up names. Nothing is drawn here.

use bevy_app::Last;
use mw_boot_bevy::hot_reload::LiveRecords;
use sf_combat::feel::{FLESH, HEAVY, LIGHT, MEDIUM, UNARMED};
use sf_combat::{GuardResult, HitFeelTable, Tier};
use sf_combat_bevy::{CombatData, HitFeelSettings, HitLanded, HitMaterial};
use sf_fx::{EffectDef, FxPlace, FxRequest, PlayFx};
use sf_records::{RecordFormat, apply_record_file};

use super::*;
use crate::tests_npc::{armed_with, frames, strike, tap_f, walker};

/// Everything asked for so far.
#[derive(Resource, Default)]
struct Asked(Vec<PlayFx>);

/// The shipped effects and rows with `text` on top, and the weapon records a guard is looked up in.
fn records(text: &str) -> Arc<RecordDb> {
    let mut db = RecordDb::new();
    sf_fx::register_kinds(&mut db).unwrap();
    db.register_serde::<sf_combat::HitFeelRowDef>(sf_combat::HIT_FEEL_KIND).unwrap();
    db.register::<tes3::esp::Weapon>("WEAP").unwrap();
    let source = db.add_source("base", &[]);
    for file in mw_base::GAME.files("records/fx/", "ron").into_iter().chain(["records/hit_feel.ron".into()]) {
        let applied = apply_record_file(&mut db, source, &mw_base::GAME.text(&file), RecordFormat::Ron).unwrap();
        assert!(applied.errors.is_empty(), "{file}: {:?}", applied.errors);
    }
    for (id, weapon_type) in [("zorp_blade", tes3::esp::WeaponType::LongBladeOneHand), ("zorp_bow", tes3::esp::WeaponType::MarksmanBow)] {
        let data = tes3::esp::WeaponData { weapon_type, ..Default::default() };
        db.define(source, RecordId::new(id), tes3::esp::Weapon { id: id.into(), data, ..Default::default() }).unwrap();
    }
    let saved = db.add_source("saved", &[]);
    assert!(apply_record_file(&mut db, saved, text, RecordFormat::Ron).unwrap().errors.is_empty());
    Arc::new(db)
}

/// The armed player, its sword drawn, and an NPC fighter before it.
fn fight() -> (App, Entity, Entity) {
    let (mut app, player) = armed_with(|app| {
        hit_feel::add(app, Some(records("[]")));
        app.init_resource::<Asked>().add_systems(Last, |mut m: MessageReader<FxRequest>, mut asked: ResMut<Asked>| {
            asked.0.extend(m.read().map(|r| match r {
                FxRequest::Play(p) => p.clone(),
                FxRequest::Stop(_) => panic!("a hit's effect ends by itself"),
            }));
        });
    });
    let npc = walker(&mut app, player, 1.2);
    tap_f(&mut app);
    frames(&mut app, 5);
    (app, player, npc)
}

fn asked(app: &mut App) -> Vec<PlayFx> {
    std::mem::take(&mut app.world_mut().resource_mut::<Asked>().0)
}

/// A blow of `player` on `npc` as the fight reports it, met by `guard`: the ids asked for.
fn blow(app: &mut App, hit: HitLanded, guard: GuardResult) -> Vec<String> {
    app.world_mut().write_message(HitLanded { guard, ..hit });
    frames(app, 3);
    asked(app).iter().map(|p| p.effect.as_str().to_owned()).collect()
}

fn made_of(app: &mut App, who: Entity, material: &str) {
    app.world_mut().entity_mut(who).insert(HitMaterial { body: vec![sf_action::TagId::of(material)], guard: None });
}

/// A real swing, with hit feel on and off: one request a blow, at the contact, along attacker to defender.
#[test]
fn feel_row_picks_the_effect() {
    let (mut app, _, npc) = fight();
    let first = strike(&mut app, npc, 1, 6);
    let one = asked(&mut app);
    assert_eq!((first.len(), one.len()), (1, 1), "{one:?}");
    assert_eq!((one[0].effect.as_str(), one[0].at), ("hit_flesh", FxPlace::World(first[0].1.point)));
    assert!(one[0].dir.distance(Vec3::Z) < 0.05 && one[0].key.is_none(), "{one:?}");
    app.world_mut().resource_mut::<combat::CombatTuning>().hit_feel = false;
    made_of(&mut app, npc, "heavy_armor");
    let hits = strike(&mut app, npc, 2, 6);
    assert!(!app.world().resource::<HitFeelSettings>().enabled);
    let two = asked(&mut app);
    assert_eq!((hits.len(), two.len(), two[0].effect.as_str()), (2, 1, "hit_metal"), "hit feel off hides no effect");
}

/// The weapon the defender holds, by its type; bare hands: the body.
#[test]
fn guard_uses_its_material() {
    let (mut app, player, npc) = fight();
    let hit = HitLanded { attacker: npc, defender: player, ..strike(&mut app, npc, 1, 6)[0].1 };
    asked(&mut app);
    assert_eq!(blow(&mut app, hit, GuardResult::Held), ["hit_flesh"], "nothing in its hands");
    for (weapon, effect) in [("zorp_blade", "hit_metal"), ("zorp_bow", "hit_wood")] {
        let avatar = tests_weapon_class::hold(&mut app, player, weapon);
        assert_eq!(blow(&mut app, hit, GuardResult::Held), [effect]);
        assert_eq!(blow(&mut app, hit, GuardResult::Broken), [effect]);
        assert_eq!(blow(&mut app, hit, GuardResult::Unguarded), ["hit_flesh"], "past the guard");
        app.world_mut().entity_mut(avatar).despawn();
    }
}

/// A material no code knows gets a look by a saved file; an effect that is not there, "none" and no row ask for nothing.
#[test]
fn one_more_material_needs_only_a_saved_file() {
    let (mut app, _, npc) = fight();
    let hit = strike(&mut app, npc, 1, 6)[0].1;
    asked(&mut app);
    made_of(&mut app, npc, "zorpstuff");
    assert_eq!(blow(&mut app, hit, GuardResult::Unguarded), [""; 0], "no row");
    for (vfx, want) in [("my_made_up_goo", vec!["my_made_up_goo"]), ("not_there", vec![]), ("none", vec![])] {
        let text = format!(
            r#"[define(kind: "sf.fx.effect", id: "my_made_up_goo", value: (emitters: [(spawn: Burst(3), life_s: (0.1, 0.2), size_m: [(0.0, 0.1)], color: [(0.0, (1.0, 1.0, 1.0, 1.0))])])),
                define(kind: "sf.combat.hit_feel", id: "anything", value: (material: "zorpstuff", feel: (vfx: "{vfx}")))]"#
        );
        app.insert_resource(LiveRecords(records(&text)));
        frames(&mut app, 1);
        assert_eq!(blow(&mut app, hit, GuardResult::Unguarded), want, "{vfx}");
    }
}

/// The shipped rows only say what is seen: every number of the fight and its feel is the built-in one.
#[test]
fn shipped_rows_change_no_number() {
    let (app, ..) = fight();
    let (table, plain) = (&app.world().resource::<CombatData>().movesets.feel, HitFeelTable::default());
    assert_ne!(*table, plain, "they are loaded");
    let db = records("[]");
    for (_, row) in db.iter::<sf_combat::HitFeelRowDef>() {
        assert!(db.get::<EffectDef>(&RecordId::new(row.feel.vfx.as_deref().unwrap())).is_some());
        for class in [LIGHT, MEDIUM, HEAVY, UNARMED] {
            for tier in [Tier::Additive, Tier::Small, Tier::Medium, Tier::Large, Tier::Knockdown, Tier::Death] {
                for material in [FLESH, sf_action::TagId::of(&row.material)] {
                    let feel = table.feel(class, tier, material);
                    assert_eq!(sf_combat::HitFeel { vfx: plain.builtin(class, tier).vfx, ..feel }, plain.feel(class, tier, material));
                }
                assert!((table.stop_s(class, tier) - plain.stop_s(class, tier)).abs() < 1e-9);
            }
        }
    }
}
