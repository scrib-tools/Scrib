//! What is heard of a real fight, headless, with the shipped rows: hit, guarded, missed; the player and a creature struck; both views;
//! each switch off.

use bevy_app::{App, Last};
use bevy_ecs::prelude::*;
use sf_audio_bevy::sf_audio::CueDef;
use sf_audio_bevy::{PlaySound, SoundAt};
use sf_character_bevy::Character;
use sf_combat::GuardResult;
use sf_combat_bevy::{Combatant, HitLanded, HitMaterial, SwingCue};
use sf_console_bevy::sf_tunables_bevy::Value;
use sf_records::RecordId;

use crate::tests_hit_fx::{fight, records, set};
use crate::tests_npc::{frames, strike};

#[derive(Resource, Default)]
struct Heard(Vec<(String, SoundAt)>);

fn stage() -> (App, Entity, Entity) {
    let (mut app, player, npc) = fight();
    app.init_resource::<Heard>().add_systems(Last, |mut m: MessageReader<PlaySound>, mut h: ResMut<Heard>| {
        h.0.extend(m.read().map(|p| (p.cue.as_str().to_owned(), p.at)));
    });
    frames(&mut app, 3);
    app.world_mut().resource_mut::<Heard>().0.clear();
    (app, player, npc)
}

fn heard(app: &mut App) -> Vec<(String, SoundAt)> {
    std::mem::take(&mut app.world_mut().resource_mut::<Heard>().0)
}

fn on(who: Entity, cues: &[&str]) -> Vec<(String, SoundAt)> {
    cues.iter().map(|c| ((*c).to_owned(), SoundAt::Entity(who))).collect()
}

/// `hit` again as the fight reports it, met by `guard`.
fn blow(app: &mut App, hit: HitLanded, guard: GuardResult) -> Vec<(String, SoundAt)> {
    app.world_mut().write_message(HitLanded { guard, ..hit });
    frames(app, 3);
    heard(app)
}

/// A real swing in either view: the swing on the attacker, then the wound and the weapon on the struck one. Out of reach: the swing alone.
#[test]
fn a_hit_is_told_from_a_miss_in_both_views() {
    for view in [sf_camera::ViewChoice::ThirdPerson, sf_camera::ViewChoice::FirstPerson] {
        let (mut app, player, npc) = stage();
        for mut cam in app.world_mut().query::<&mut sf_camera_bevy::PlayerCamera>().iter_mut(app.world_mut()) {
            cam.settings.view = view;
        }
        strike(&mut app, npc, 1, 6);
        frames(&mut app, 60);
        let hit: Vec<_> = on(player, &["blow_swing_light"]).into_iter().chain(on(npc, &["blow_wound", "blow_fist"])).collect();
        assert_eq!(heard(&mut app), hit, "{view:?}");
        app.world_mut().entity_mut(npc).despawn();
        strike(&mut app, npc, 1, 1);
        frames(&mut app, 90);
        assert_eq!(heard(&mut app), on(player, &["blow_swing_light"]), "a miss, {view:?}");
    }
}

/// Guarded: the guard's weapon, never the wound; the player and a creature as the struck one; armour over the wound.
#[test]
fn a_guard_and_every_victim_sound_their_own() {
    let (mut app, player, npc) = stage();
    let hit = strike(&mut app, npc, 1, 6)[0].1;
    frames(&mut app, 60);
    heard(&mut app);
    assert_eq!(blow(&mut app, hit, GuardResult::Held), on(npc, &["blow_guard_bare"]));
    let back = HitLanded { attacker: npc, defender: player, ..hit };
    assert_eq!(blow(&mut app, back, GuardResult::Unguarded), on(player, &["blow_wound", "blow_fist"]));
    for (weapon, cues) in [("zorp_blade", &["blow_guard_metal", "blow_guard_ring"][..]), ("zorp_bow", &["blow_guard_wood"])] {
        let avatar = crate::tests_weapon_class::hold(&mut app, player, weapon);
        assert_eq!(blow(&mut app, back, GuardResult::Held), on(player, cues));
        assert_eq!(blow(&mut app, hit, GuardResult::Unguarded), on(npc, &["blow_wound"]), "{weapon} adds nothing");
        app.world_mut().entity_mut(avatar).despawn();
    }
    app.world_mut().entity_mut(npc).insert(HitMaterial { body: vec![mw_combat::feel::HEAVY_ARMOR], guard: None });
    assert_eq!(blow(&mut app, hit, GuardResult::Unguarded), on(npc, &["blow_heavy_armor", "blow_wound", "blow_fist"]));
    app.world_mut().entity_mut(npc).insert(Character::record(mw_actors::CREATURE_KIND, RecordId::new("zorp_beast_1"))).remove::<HitMaterial>();
    frames(&mut app, 2);
    assert_eq!(blow(&mut app, hit, GuardResult::Unguarded), on(npc, &["blow_wound", "blow_fist"]), "a creature");
    assert_eq!(blow(&mut app, hit, GuardResult::Held), on(npc, &["blow_guard_bare"]), "a creature on guard");
}

/// One more weapon and one more material: a saved file.
#[test]
fn one_more_weapon_or_material_needs_only_a_file() {
    let (mut app, _, npc) = stage();
    let hit = strike(&mut app, npc, 1, 6)[0].1;
    frames(&mut app, 60);
    heard(&mut app);
    let text = r#"[
        define(kind: "sf.combat.hit_feel", id: "zorp", value: (material: "zorpstuff", feel: (sound: ["squelch", "gone"]))),
        patch(kind: "sf.combat.weapon_sound", id: "none", set: {"hit": ["bonk"]}),
    ]"#;
    app.insert_resource(mw_boot_bevy::hot_reload::LiveRecords(records(text)));
    app.world_mut().entity_mut(npc).insert(HitMaterial { body: vec![sf_action::TagId::of("zorpstuff")], guard: None });
    frames(&mut app, 2);
    assert_eq!(blow(&mut app, hit, GuardResult::Unguarded), on(npc, &["squelch", "gone", "bonk"]));
}

#[test]
fn each_switch_off_is_silent_and_changes_no_fight() {
    let (mut app, _, npc) = stage();
    set(&mut app, "combat.sound.swing.enabled", Value::Bool(false));
    frames(&mut app, 2);
    strike(&mut app, npc, 1, 6);
    frames(&mut app, 60);
    assert_eq!(heard(&mut app), on(npc, &["blow_wound", "blow_fist"]), "no swing");
    set(&mut app, "combat.sound.enabled", Value::Bool(false));
    set(&mut app, "combat.sound.swing.enabled", Value::Bool(true));
    frames(&mut app, 2);
    let health = |app: &App| app.world().get::<Combatant>(npc).unwrap().fighter.vitals.health.cur;
    let before = health(&app);
    strike(&mut app, npc, 2, 6);
    frames(&mut app, 60);
    assert!(heard(&mut app).is_empty() && health(&app) < before);
    assert!(app.world().resource::<Messages<SwingCue>>().is_empty(), "and nobody is told");
}

/// Every cue the shipped rows name is a shipped cue.
#[test]
fn shipped_rows_name_shipped_cues() {
    let db = records("[]");
    let rows = db.iter::<sf_combat::HitFeelRowDef>().flat_map(|(_, r)| r.feel.sound.clone().unwrap_or_default());
    let weapons = db.iter::<sf_combat::sounds::WeaponSoundDef>().flat_map(|(_, r)| [r.swing.clone(), r.hit.clone()]).flatten().flatten();
    let named: Vec<_> = rows.chain(weapons).collect();
    assert!(named.len() > 20);
    for cue in named {
        assert!(db.get::<CueDef>(&RecordId::new(&cue)).is_some(), "{cue}");
    }
}
