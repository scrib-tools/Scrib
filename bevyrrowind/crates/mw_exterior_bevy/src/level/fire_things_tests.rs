//! IN-FIRE is reachable (scene `level-fire-things`): the shipped level, records and vocabulary. The verbs' way through the player's own
//! prompt is the touch lab's test; here a use is the outcome it ends in.

use bevy::prelude::*;
use sf_effects_bevy::sf_effects::{Tag, WorldRules};
use sf_interaction_bevy::sf_interaction::{TagId, rank_verbs};
use sf_level_bevy::points::points;
use sf_records::{RecordDb, RecordFormat, apply_record_file};

const FILES: [&str; 3] = ["records/interaction.ron", "records/world_reacts.ron", "records/fire_things.ron"];

fn db() -> RecordDb {
    let mut db = RecordDb::new();
    sf_effects_bevy::sf_effects::register_kinds(&mut db).unwrap();
    sf_interaction_bevy::sf_interaction::data::register_kinds(&mut db).unwrap();
    let source = db.add_source("base", &[]);
    for file in FILES {
        apply_record_file(&mut db, source, &mw_base::GAME.text(file), RecordFormat::Ron).unwrap();
    }
    db
}

/// Every object of the level has its def, its verbs change with its states, and what a hand does to it starts them.
#[test]
fn each_thing_can_be_set_alight_and_offers_what_fits_its_state() {
    let db = db();
    let (rules, issues) = WorldRules::build(&db, |_| true);
    assert!(issues.is_empty(), "{issues:?}");
    let mut app = App::new();
    app.add_message::<sf_interaction_bevy::InteractionDataChanged>();
    app.insert_resource(mw_interaction_bevy::PackVocabulary(mw_interaction::data::vocabulary()));
    mw_interaction_bevy::data::rebuild(app.world_mut(), &db);
    let mut data = app.world_mut().resource_mut::<sf_interaction_bevy::InteractionData>();
    let ours: Vec<String> = data.issues().iter().map(|i| format!("{i:?}")).filter(|i| i.contains("fire/")).collect();
    assert!(ours.is_empty(), "{ours:?}");

    let level = crate::level::find("fire-things").expect("the level loads").1;
    let points = points(&level);
    assert_eq!(points.len(), 9, "five crates, a pit, three lamps");
    for p in points {
        let object = &level.objects[p.index];
        let sf_interaction_bevy::Resolved::Data(def) = data.resolve(&p.facts(), None) else { panic!("{} has no def", p.def) };
        let own: Vec<Tag> = object.tags.iter().map(|t| Tag::new(t)).collect();
        let mut states = rules.carrier(&own);
        let offers = |states: &sf_effects_bevy::sf_effects::WorldStates| {
            let mut tags: Vec<TagId> = states.running().map(|s| TagId::of(rules.state(s).tag.as_str())).collect();
            if rules.lamp_of(&own).is_some_and(|lamp| states.running().any(|s| s == lamp)) {
                tags.push(TagId::of("lit"));
            }
            rank_verbs(&def.def, p.placement, &tags, |_| true).iter().map(|v| v.verb).collect::<Vec<_>>()
        };
        let cold = offers(&states);
        assert_eq!(cold.len(), 1, "{} offers one thing", p.def);
        if let Some(outcome) = data.outcome(&def.def, cold[0]) {
            let meets: Vec<Tag> = outcome.host.meets.iter().map(|t| Tag::new(t)).collect();
            assert!(rules.meet(&mut states, &meets), "{}: a hand lights it", p.def);
        } else {
            assert!(rules.set(&mut states, rules.lamp_of(&own).expect("a lamp"), true));
        }
        assert!(!offers(&states).contains(&cold[0]), "{}: not twice", p.def);
        assert!(rules.meet(&mut states, &[Tag::new("element.water")]), "{}: water puts it out", p.def);
        assert!(!rules.has(&states, &Tag::new("state.burning")) && !rules.has(&states, &Tag::new("state.lamp_lit")));
    }
    let kit = crate::level::kit::find("fire-things").unwrap().expect("a panel");
    assert_eq!(kit.sections.len(), 1);
}

/// Morrowind's own objects by the shipped records: a crate, a basket and a sack burn, an urn and a bottle do not, its lamps are put out
/// by water and lit by fire, and rain leaves them alone.
#[test]
fn the_games_own_things_react_by_their_material() {
    let (rules, issues) = WorldRules::build(&db(), |_| true);
    assert!(issues.is_empty(), "{issues:?}");
    let has = |states: &sf_effects_bevy::sf_effects::WorldStates, tag: &str| rules.has(states, &Tag::new(tag));
    for (material, burns) in [("wood", true), ("straw", true), ("cloth", true), ("clay", false), ("glass", false), ("metal", false)] {
        let mut states = rules.carrier(&rules.made_of(|name| name == material, false));
        rules.meet(&mut states, &[Tag::new("spread.fire")]);
        assert_eq!(has(&states, "state.burning"), burns, "{material}");
    }
    let own = rules.made_of(|_| false, true);
    let lamp = rules.lamp_of(&own).expect("a lamp has a state");
    assert_eq!(rules.state(lamp).fx, None, "it shows its own flame");
    let mut states = rules.carrier(&own);
    rules.set(&mut states, lamp, true);
    rules.meet(&mut states, &[Tag::new("weather.rain")]);
    assert!(has(&states, "state.light_lit"));
    rules.meet(&mut states, &[Tag::new("element.water")]);
    assert!(!has(&states, "state.light_lit"));
    let mut dry = rules.carrier(&own);
    rules.meet(&mut dry, &[Tag::new("spread.fire")]);
    assert!(has(&dry, "state.light_lit"));
}
