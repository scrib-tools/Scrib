//! `AI30`: notices become bark cues in order, one per notice that speaks, with the concept from the concern kind's
//! data, the generic notice concept otherwise, `bark.flee` on a Flee rung, and nothing for a glance, a heavy rung or a
//! body-less (tier 0) actor.

use bevy_app::{App, FixedUpdate};
use bevy_ecs::message::Messages;
use bevy_ecs::prelude::*;
use glam::DVec3;
use sf_ai::{ConcernFeeds, ConcernId, NoticeAct, Noticed, Rung, Tier};
use sf_coords::WorldPos;
use sf_ids::ActorKey;
use sf_records::RecordId;
use sf_rpg::barks::{BarkCue, BarkUrgency};
use sf_rpg::rules::{DialogueTick, FactValue, event};
use sf_world::{Location, WorldspaceId};

use crate::barks::{self, FLEE, NOTICE};
use crate::{AiConcernFeeds, AiNoticed};

fn noticed(feeds: &ConcernFeeds, actor: u128, body: bool, kind: &str, rung: Rung) -> AiNoticed {
    let act = NoticeAct::of(rung).expect("a rung that acts");
    AiNoticed {
        actor: ActorKey(actor),
        entity: body.then(|| Entity::from_raw_u32(u32::try_from(actor).unwrap()).unwrap()),
        tier: if body { Tier::Full } else { Tier::Logical },
        noticed: Noticed {
            concern: ConcernId(0),
            kind: feeds.kind(kind).unwrap(),
            rung,
            act,
            severity: 0.5,
            at: Location::new(WorldspaceId::new("w"), WorldPos::from_f64(DVec3::ZERO)),
        },
        investigation: None,
    }
}

fn want(actor: u128, concept: &str, urgency: BarkUrgency, kind: &str, tick: DialogueTick) -> BarkCue {
    BarkCue::new(ActorKey(actor), concept, urgency, tick).with(event::REASON, FactValue::Id(RecordId::new(kind)))
}

#[test]
fn each_notice_that_speaks_cues_one_bark_in_order() {
    let feeds = ConcernFeeds::defaults();
    let mut app = App::new();
    app.add_message::<AiNoticed>().insert_resource(AiConcernFeeds::new(feeds.clone())).insert_resource(DialogueTick(7));
    barks::add(&mut app);
    let sent = [
        noticed(&feeds, 1, true, "trespass", Rung::Bark),
        noticed(&feeds, 2, true, "weapon_drawn", Rung::Glance),
        noticed(&feeds, 3, true, "crowding", Rung::Bark),
        noticed(&feeds, 4, true, "fire", Rung::Flee),
        noticed(&feeds, 5, true, "harm", Rung::Investigate),
        noticed(&feeds, 6, false, "nuisance", Rung::Bark),
        noticed(&feeds, 7, true, "loitering", Rung::Bark),
    ];
    for n in sent {
        app.world_mut().write_message(n);
    }
    app.world_mut().run_schedule(FixedUpdate);
    let messages = app.world().resource::<Messages<BarkCue>>();
    let got: Vec<BarkCue> = messages.get_cursor().read(messages).cloned().collect();
    let tick = DialogueTick(7);
    assert_eq!(
        got,
        [
            want(1, "bark.intruder", BarkUrgency::Reaction, "trespass", tick),
            want(3, NOTICE, BarkUrgency::Reaction, "crowding", tick),
            want(4, FLEE, BarkUrgency::Alarm, "fire", tick),
            want(7, "bark.intruder", BarkUrgency::Reaction, "loitering", tick),
        ]
    );
}

#[test]
fn a_concern_kinds_concept_comes_from_its_record() {
    let mut db = sf_records::RecordDb::new();
    sf_ai::register_concern_kinds(&mut db).unwrap();
    let base = db.add_source("sf_ai", &[]);
    assert!(sf_ai::apply_default_concerns(&mut db, base).unwrap().errors.is_empty());
    let m = db.add_source("a mod", &[]);
    let text = r#"[ patch(kind: "sf.ai.concern_kind", id: "crowding", set: { "say": "bark.personal_space" }) ]"#;
    assert!(sf_records::apply_record_file(&mut db, m, text, sf_records::RecordFormat::Ron).unwrap().errors.is_empty());
    let feeds = ConcernFeeds::from_db(&db).0;
    let cue = barks::notice_cue(&noticed(&feeds, 3, true, "crowding", Rung::Bark), &feeds, DialogueTick(0)).unwrap();
    assert_eq!(cue.concept, RecordId::new("bark.personal_space"));
}
