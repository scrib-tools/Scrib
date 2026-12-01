//! Owner check AI-19's reachability over the real install (`docs/specs/test-levels.md` "AI lab", the reactions
//! yard): what the check asks the owner to do is there to do, and each NPC has what it answers with.
//! - the guard and the scholar are real NPC records whose class gives them `fight` and `flee` (the game's own
//!   pick, `mw_ai::relations::ActorTie::with_temperament` over the shipped temperament rows);
//! - each line the check expects has a voiced Voice INFO a speaker of that record can say, on the static speaker
//!   filters (id, race, class, faction, rank, sex, cell, player faction; the select filters such as `Random100`
//!   and disposition are the dialogue's, not checked here): the scholar's Hello (crowding, `bark.greet`, `MWR1c`)
//!   and Flee (pressed: Confront bent to Flee), the shopkeeper's Intruder (loitering, `bark.intruder`);
//! - the shopkeeper owns its bed once the lab is wired (`ChangeOwners`), and (with a bake) the bed is an indexed
//!   interactable, so the loitering clock finds it;
//! - the player holds a real sword and F (the default `ReadyWeapon`) draws it;
//! - the lab's lanterns are fire lights the player can snuff (`mw_interaction::light_def`).
//!
//! Not proven here: that the guard walks up (the notice drive and directive walk run on bodies; `mw_walkers_bevy`
//! concerns tests prove the guard's Confront and the walk, `sf_ai_bevy` discovery tests the push).

use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};
use tes3::esp::{Dialogue, DialogueInfo, DialogueType2, Light, LightFlags, Npc, NpcFlags, Sex, Weapon};

use super::reach_tests::{key_of, wired};
use super::tests::real_db;
use super::LEVEL;

/// The cast's temperaments as the game picks them (the shipped rows over the framework's five).
fn temperament(db: &RecordDb, id: &str) -> Option<String> {
    let mut rows = RecordDb::new();
    sf_ai::register_concern_kinds(&mut rows).unwrap();
    let source = rows.add_source("rows", &[]);
    assert!(sf_ai::apply_default_concerns(&mut rows, source).unwrap().errors.is_empty());
    let text = include_str!("../../../mw_mods/data/records/temperaments.ron");
    assert!(apply_record_file(&mut rows, source, text, RecordFormat::Ron).unwrap().errors.is_empty());
    let (t, errors) = sf_ai::Temperaments::from_db(&rows);
    assert!(errors.is_empty(), "{errors:?}");
    let npc = db.get::<Npc>(&RecordId::new(id)).unwrap_or_else(|| panic!("{id} is no NPC record"));
    let tie = mw_ai::relations::ActorTie::with_temperament(&npc.class, &npc.faction, id, &t);
    tie.temperament.and_then(|p| t.name(p)).map(str::to_owned)
}

/// Whether `info`'s static speaker filters let `npc` (record `id`) say it (`mw_rpg` `Filter::testActor` /
/// `testPlayer`, without the select filters).
fn speaker_may_say(info: &DialogueInfo, id: &str, npc: &Npc) -> bool {
    let eq = |field: &str, value: &str| field.is_empty() || field.eq_ignore_ascii_case(value);
    let female = npc.npc_flags.contains(NpcFlags::FEMALE);
    eq(&info.speaker_id, id)
        && eq(&info.speaker_race, &npc.race)
        && eq(&info.speaker_class, &npc.class)
        && eq(&info.speaker_faction, &npc.faction)
        && info.data.speaker_rank == -1
        && info.speaker_cell.is_empty()
        && info.player_faction.is_empty()
        && info.data.player_rank == -1
        && match info.data.speaker_sex {
            Sex::Any => true,
            Sex::Male => !female,
            Sex::Female => female,
        }
        && !info.sound_path.trim().is_empty()
}

/// The voiced lines of Voice topic `topic` that NPC `id` may say.
fn voiced(db: &RecordDb, topic: &str, id: &str) -> usize {
    let npc = db.get::<Npc>(&RecordId::new(id)).unwrap_or_else(|| panic!("{id} is no NPC record"));
    let is_voice = db
        .iter::<Dialogue>()
        .any(|(d, dial)| d.as_str().eq_ignore_ascii_case(topic) && dial.dialogue_type == DialogueType2::Voice);
    assert!(is_voice, "{topic} is a Voice topic");
    db.iter::<DialogueInfo>()
        .filter(|(key, _)| mw_records::keys::split_info(key).is_some_and(|(t, _)| t.eq_ignore_ascii_case(topic)))
        .filter(|(_, info)| speaker_may_say(info, id, npc))
        .count()
}

#[test]
fn the_reactions_yard_cast_answers_by_temperament_with_voiced_lines() {
    let Some(db) = real_db() else { return };
    assert_eq!(temperament(&db, "hlaalu guard").as_deref(), Some("fight"), "the guard walks up");
    assert_eq!(temperament(&db, "ienas sarandas").as_deref(), Some("flee"), "the scholar gets away");
    for (topic, id) in [("hello", "ienas sarandas"), ("flee", "ienas sarandas"), ("intruder", "clagius clanler")] {
        let n = voiced(&db, topic, id);
        eprintln!("{id}: {n} voiced {topic} lines");
        assert!(n > 0, "{id} has no voiced {topic} line");
    }
}

#[test]
fn the_shopkeeper_owns_its_bed_in_the_wired_lab() {
    use sf_interaction_bevy::ChangeOwners;
    use sf_interaction_bevy::sf_interaction::ChangeOwner;
    let Some(db) = real_db() else { return };
    let (app, lab) = wired(&db);
    let (i, _) = lab.level.placed_named("bed house 1").expect("the shopkeeper's bed");
    let bed = super::super::actors::placed_id(&lab.level.name, i);
    let owners = app.world().resource::<ChangeOwners>();
    assert_eq!(owners.get(bed).owner, Some(ChangeOwner::Actor(key_of(&lab, "clagius clanler"))));
    // The loitering clock finds owned places among the indexed interactables: the bed is one (with a bake).
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else { return };
    let Some(store) = mw_bake::default_cache_root().and_then(|root| sf_bake::Store::open(root).ok()) else {
        eprintln!("no bake cache; the bed's slots unchecked");
        return;
    };
    let Ok(manifest) = store.load_manifest(&mw_bake::profile_name(&install)) else {
        eprintln!("no bake manifest (run `bevyrrowind bake`); the bed's slots unchecked");
        return;
    };
    let defs = mw_interaction_bevy::load_defs(&store, &manifest);
    let id = &lab.level.placed[i].id;
    let def = defs.get(&RecordId::new(id)).unwrap_or_else(|| panic!("{id}: no baked def"));
    assert!(!def.slots.is_empty(), "{id}: no slot, so the loitering clock never sees it");
}

#[test]
fn the_player_draws_a_real_sword_and_can_snuff_the_lab_lanterns() {
    let Some(db) = real_db() else { return };
    let (_, level) = crate::level::find(LEVEL).expect("the ai lab level");
    assert_eq!(level.player_held.len(), 1, "the player's sword");
    assert!(db.get::<Weapon>(&RecordId::new(&level.player_held[0])).is_some(), "{} is a weapon", level.player_held[0]);
    let ready = mw_controls_bevy::Control::ReadyWeapon.def();
    assert!(ready.defaults.iter().any(|k| k == "key:KeyF"), "F draws: {:?}", ready.defaults);
    let lamps: Vec<&str> = level.placed.iter().filter(|p| p.name.as_deref().is_some_and(|n| n.starts_with("lamp "))).map(|p| p.id.as_str()).collect();
    assert_eq!(lamps.len(), 6);
    for id in lamps {
        let light = db.get::<Light>(&RecordId::new(id)).unwrap_or_else(|| panic!("{id} is no light"));
        let flags = light.data.flags;
        #[allow(clippy::cast_precision_loss)] // a radius in game units
        let facts = mw_interaction::LightFacts {
            radius_m: mw_world::convert::meters(light.data.radius as f32),
            fire: flags.contains(LightFlags::FIRE),
            carryable: flags.contains(LightFlags::CAN_CARRY),
            negative: flags.contains(LightFlags::NEGATIVE),
            off_by_default: flags.contains(LightFlags::OFF_BY_DEFAULT),
        };
        assert!(mw_interaction::light_def(&facts).is_some(), "{id}: no snuff verb ({facts:?})");
        eprintln!("{id}: snuffable, carryable {} (carryable: Snuff is on the hold-E list)", facts.carryable);
    }
}
