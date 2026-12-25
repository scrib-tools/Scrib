//! What a landed blow asks to be drawn (`hit_feel::show_hits`), headless, through the game's fight: a player's swing on an NPC
//! fighter with the shipped hit feel rows, and rows of a saved file under made-up names. Nothing is drawn here.

use bevy_app::Last;
use mw_boot_bevy::hot_reload::LiveRecords;
use sf_console_bevy::sf_tunables_bevy::{SetBy, Tunables};
use sf_combat::feel::{FLESH, HEAVY, LIGHT, MEDIUM, UNARMED};
use sf_combat::{GuardResult, HitFeelTable, Tier};
use sf_audio_bevy::PlaySound;
use sf_character_bevy::Character;
use sf_combat_bevy::{CombatData, Combatant, HitFeelCue, HitFeelSettings, HitLanded, HitMaterial};
use sf_fx::{EffectDef, FxPlace, FxRequest, PlayFx};
use sf_records::{RecordFormat, apply_record_file};

use super::*;
use crate::tests_npc::{Log, armed_with, creature, creature_asset, frames, strike, tap_f, wait_rig, walker};

/// Everything asked for so far.
#[derive(Resource, Default)]
struct Asked(Vec<PlayFx>);

/// The shipped effects and rows with `text` on top, and the weapon records a guard is looked up in.
pub(crate) fn records(text: &str) -> Arc<RecordDb> {
    let mut db = RecordDb::new();
    sf_fx::register_kinds(&mut db).unwrap();
    db.register_serde::<sf_combat::HitFeelRowDef>(sf_combat::HIT_FEEL_KIND).unwrap();
    db.register_serde::<sf_combat::sounds::SurfaceSoundDef>(sf_combat::sounds::SURFACE_SOUND_KIND).unwrap();
    db.register_serde::<sf_combat::sounds::WeaponSoundDef>(sf_combat::sounds::WEAPON_SOUND_KIND).unwrap();
    sf_audio_bevy::sf_audio::register_kinds(&mut db).unwrap();
    db.register::<tes3::esp::Weapon>("WEAP").unwrap();
    db.register::<tes3::esp::Creature>(mw_actors::CREATURE_KIND).unwrap();
    db.register::<tes3::esp::LeveledCreature>(mw_actors::LEVELED_CREATURE_KIND).unwrap();
    let source = db.add_source("base", &[]);
    for file in mw_base::GAME.files("records/fx/", "ron").into_iter().chain(["records/hit_feel.ron", "records/blow_sounds.ron"].map(Into::into)) {
        let applied = apply_record_file(&mut db, source, &mw_base::GAME.text(&file), RecordFormat::Ron).unwrap();
        assert!(applied.errors.is_empty(), "{file}: {:?}", applied.errors);
    }
    for (id, weapon_type) in [("zorp_blade", tes3::esp::WeaponType::LongBladeOneHand), ("zorp_bow", tes3::esp::WeaponType::MarksmanBow)] {
        let data = tes3::esp::WeaponData { weapon_type, ..Default::default() };
        db.define(source, RecordId::new(id), tes3::esp::Weapon { id: id.into(), data, ..Default::default() }).unwrap();
    }
    for blood_type in 0..8 {
        let id = format!("zorp_beast_{blood_type}");
        db.define(source, RecordId::new(&id), tes3::esp::Creature { id, blood_type, ..Default::default() }).unwrap();
    }
    // The lowest level is the one drawn.
    let creatures = vec![("zorp_beast_0".into(), 9), ("zorp_beast_1".into(), 2)];
    db.define(source, RecordId::new("zorp_list"), tes3::esp::LeveledCreature { id: "zorp_list".into(), creatures, ..Default::default() }).unwrap();
    let saved = db.add_source("saved", &[]);
    assert!(apply_record_file(&mut db, saved, text, RecordFormat::Ron).unwrap().errors.is_empty());
    Arc::new(db)
}

/// The armed player, its sword drawn, and an NPC fighter before it.
pub(crate) fn fight() -> (App, Entity, Entity) {
    let (mut app, player) = armed_with(|app| {
        hit_feel::add(app, Some(records("[]")));
        app.init_resource::<Asked>().add_systems(Last, |mut m: MessageReader<FxRequest>, mut asked: ResMut<Asked>| {
            asked.0.extend(m.read().map(|r| match r {
                FxRequest::Play(p) => p.clone(),
                FxRequest::Stop(_) | FxRequest::Amount(..) => panic!("a hit's effect ends by itself"),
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

/// `fx.hits.enabled` off: the blow lands and shows nothing; on again, the next one does.
#[test]
fn switched_off_a_blow_shows_nothing() {
    use sf_console_bevy::sf_tunables_bevy::Value;
    let (mut app, _, npc) = fight();
    for (on, n) in [(false, 0), (true, 1)] {
        set(&mut app, "fx.hits.enabled", Value::Bool(on));
        frames(&mut app, 2);
        assert_eq!((strike(&mut app, npc, 1, 6).len(), asked(&mut app).len()), (1, n), "{on}");
        frames(&mut app, 60);
        app.world_mut().resource_mut::<Log>().hits.clear();
    }
}

/// Sets a tunable as a mod or the console does.
pub(crate) fn set(app: &mut App, name: &str, value: sf_console_bevy::sf_tunables_bevy::Value) {
    let mut t = app.world_mut().resource_mut::<Tunables>();
    let id = t.id(name).unwrap_or_else(|| panic!("{name} is registered"));
    t.set_by(id, value, SetBy::Console).unwrap();
}

/// BG-415: the declared numbers and the switch of the hit feel reach the fight, and stay when the rows are read again.
#[test]
fn hit_feel_overrides_reach_the_cue() {
    use sf_console_bevy::sf_tunables_bevy::Value;
    #[derive(Resource, Default)]
    struct Cues(Vec<HitFeelCue>);
    let (mut app, _, npc) = fight();
    app.init_resource::<Cues>().add_systems(Last, |mut m: MessageReader<HitFeelCue>, mut out: ResMut<Cues>| out.0.extend(m.read()));
    let hit = HitLanded { feel: MEDIUM, tier: Tier::Small, ..strike(&mut app, npc, 1, 6)[0].1 };
    let felt = |app: &mut App| {
        app.world_mut().resource_mut::<Cues>().0.clear();
        blow(app, hit, GuardResult::Unguarded);
        std::mem::take(&mut app.world_mut().resource_mut::<Cues>().0)
    };
    let shipped = felt(&mut app)[0].feel;
    assert_eq!(shipped, app.world().resource::<CombatData>().movesets.feel.feel(MEDIUM, Tier::Small, FLESH));
    assert!((shipped.trauma_attacker - 0.16).abs() < 1e-6 && (shipped.stop_s - 0.045).abs() < 1e-6, "the declared numbers: {shipped:?}");
    set(&mut app, "combat.feel.trauma.small", Value::Float(0.5));
    set(&mut app, "combat.feel.stop.small", Value::Float(0.2));
    frames(&mut app, 2);
    let over = felt(&mut app)[0].feel;
    assert!((over.trauma_attacker - 0.5).abs() < 1e-6 && (over.stop_s - 0.2).abs() < 1e-6, "{over:?}");
    // The rows are read again (a saved file).
    app.insert_resource(LiveRecords(records("[]")));
    frames(&mut app, 2);
    assert_eq!(felt(&mut app)[0].feel, over, "the override survives a reload");
    set(&mut app, "combat.feel.enabled", Value::Bool(false));
    frames(&mut app, 2);
    assert!(felt(&mut app).is_empty(), "switched off by its tunable");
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

/// `npc`'s drawn body carries `items`, nothing was given: what dressing a record with its own loadout leaves on it.
pub(crate) fn carries(app: &mut App, npc: Entity, items: &[&str]) {
    use sf_character::{Hand, HeldItem};
    let item = |id: &&str| HeldItem { item: RecordId::new(id), model: sf_vfs::VfsPath::new("a.nif").unwrap(), hand: Hand::Main, drawn: None, sheathed: None, light: None };
    let props = items.iter().map(|i| sf_character_bevy::HeldProp::bare(item(i), Entity::PLACEHOLDER)).collect();
    let mut held = sf_character_bevy::HeldProps::default();
    held.props = props;
    app.world_mut().entity_mut(npc).insert(held);
}

/// BG-417: an NPC whose weapon is its record's own guards with it; one with nothing (or no weapon) in hand with its body.
/// Its blows keep their numbers: the attack still asks the given weapon only.
#[test]
fn an_npc_guards_with_its_records_own_weapon() {
    let (mut app, _, npc) = fight();
    let hit = strike(&mut app, npc, 1, 6)[0].1;
    asked(&mut app);
    for (items, effect) in [(vec![], "hit_flesh"), (vec!["zorp_lamp"], "hit_flesh"), (vec!["zorp_lamp", "zorp_blade"], "hit_metal"), (vec!["zorp_bow"], "hit_wood")] {
        carries(&mut app, npc, &items);
        assert_eq!(blow(&mut app, hit, GuardResult::Held), [effect], "{items:?}");
        assert_eq!(blow(&mut app, hit, GuardResult::Broken), [effect], "{items:?}");
        assert_eq!(blow(&mut app, hit, GuardResult::Unguarded), ["hit_flesh"], "past the guard, {items:?}");
        let character = app.world().get::<Character>(npc).unwrap();
        assert!(defense::held_weapon(&records("[]"), character).is_none(), "nothing was given");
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

/// What one fight came to: every hit, move start and death, the health after the first blow, the sounds, the feel of each hit without its effect.
#[derive(Debug, PartialEq)]
struct Told {
    hits: Vec<(u32, HitLanded)>,
    starts: Vec<(u32, Entity, RuleKey)>,
    died: Vec<Entity>,
    health: f32,
    sounds: Vec<PlaySound>,
    feel: Vec<sf_combat::HitFeel>,
}

/// A swing at a body of the creature record `id`, a guarded blow, then swings until it is dead: the effects of the first two,
/// and the rest.
fn fight_a(id: &str) -> (Vec<String>, Told) {
    #[derive(Resource, Default)]
    struct Heard(Vec<PlaySound>, Vec<sf_combat::HitFeel>);
    let (mut app, _, npc) = fight();
    app.init_resource::<Heard>().add_systems(
        Last,
        |mut s: MessageReader<PlaySound>, mut c: MessageReader<HitFeelCue>, mut heard: ResMut<Heard>| {
            heard.0.extend(s.read().cloned());
            heard.1.extend(c.read().map(|c| sf_combat::HitFeel { vfx: None, ..c.feel }));
        },
    );
    app.world_mut().entity_mut(npc).insert(Character::record(mw_actors::CREATURE_KIND, RecordId::new(id))).remove::<HitMaterial>();
    let hit = strike(&mut app, npc, 1, 6)[0].1;
    let health = app.world().get::<Combatant>(npc).unwrap().fighter.vitals.health.cur;
    let mut effects: Vec<String> = asked(&mut app).iter().map(|p| p.effect.as_str().to_owned()).collect();
    effects.extend(blow(&mut app, hit, GuardResult::Held));
    strike(&mut app, npc, 4, 12);
    let heard = app.world_mut().remove_resource::<Heard>().unwrap();
    let log = app.world_mut().remove_resource::<Log>().unwrap();
    (effects, Told { hits: log.hits, starts: log.starts, died: log.died, health, sounds: heard.0, feel: heard.1 })
}

/// A creature shows what its record's blood type is made of, and that is all it changes: the same fight to the tick, the same
/// sounds, for every type.
#[test]
fn blood_type_changes_only_the_effect() {
    let (effects, plain) = fight_a("zorp_beast_0");
    assert_eq!(effects, ["hit_flesh"; 2]);
    assert!(plain.hits.len() >= 3 && plain.died.len() == 1 && !plain.starts.is_empty() && !plain.sounds.is_empty() && plain.feel.len() == plain.hits.len(), "{plain:?}");
    for (n, effect) in [(1, "hit_bone"), (2, "hit_metal"), (3, "hit_flesh"), (7, "hit_flesh")] {
        let (effects, told) = fight_a(&format!("zorp_beast_{n}"));
        assert_eq!(effects, [effect; 2], "type {n}");
        assert_eq!(told, plain, "type {n}");
    }
}

/// A placed levelled list, promoted on its own rig: struck as the creature it is drawn as.
#[test]
fn a_levelled_creature_is_what_it_is_drawn_as() {
    let (mut app, player, npc) = fight();
    app.world_mut().entity_mut(npc).despawn();
    let beast = creature(&mut app, player, 1.2, "zorprig", creature_asset(&["Attack1", "Hit1"]));
    app.world_mut().entity_mut(beast).insert(Character::record(mw_actors::LEVELED_CREATURE_KIND, RecordId::new("zorp_list")));
    wait_rig(&mut app, "zorprig");
    frames(&mut app, 5);
    asked(&mut app);
    strike(&mut app, beast, 1, 6);
    assert_eq!(asked(&mut app)[0].effect.as_str(), "hit_bone");
}

/// Prints what the install's creatures are made of (is there one to look at?).
#[test]
#[ignore = "measurement: creatures per blood type in the install"]
fn creatures_per_blood_type() {
    let Some(game) = mw_testkit::game() else { return };
    let mut by_type = std::collections::BTreeMap::<u8, Vec<&str>>::new();
    for (id, c) in game.db.iter::<tes3::esp::Creature>() {
        by_type.entry(c.blood_type).or_default().push(id.as_str());
    }
    for (n, ids) in by_type {
        println!("type {n}: {} creatures, {}", ids.len(), ids[..ids.len().min(8)].join(", "));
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
        assert!(row.feel.vfx.as_deref().is_none_or(|v| db.get::<EffectDef>(&RecordId::new(v)).is_some()));
        for class in [LIGHT, MEDIUM, HEAVY, UNARMED] {
            for tier in [Tier::Additive, Tier::Small, Tier::Medium, Tier::Large, Tier::Knockdown, Tier::Death] {
                for material in [FLESH, sf_action::TagId::of(&row.material)] {
                    let feel = table.feel(class, tier, material);
                    assert_eq!(sf_combat::HitFeel { vfx: plain.builtin(class, tier).vfx, sound: plain.builtin(class, tier).sound, ..feel }, plain.feel(class, tier, material));
                }
                assert!((table.stop_s(class, tier) - plain.stop_s(class, tier)).abs() < 1e-9);
            }
        }
    }
}
