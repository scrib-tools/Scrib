//! `LW-AI1` game-side test: the player's current jurisdiction reaches the host, and a stand-in marker
//! (the AI's `AiConcerning` after the merge) follows the host's concern on the player's body.

use bevy_app::FixedUpdate;
use mw_game_core::player::PlayerBody;
use sf_crime::{Assessment, OffenceAttempt, PlaceView, ReportPlan};
use sf_crime_bevy::{CrimeConcerns, OffenceAssessed};

use super::*;
use crate::concern::mirror_concern;

#[derive(Component, Default)]
struct StandIn;

fn tick(app: &mut App) {
    app.world_mut().run_schedule(FixedUpdate);
}

fn marked(app: &mut App) -> bool {
    let mut q = app.world_mut().query_filtered::<(), (With<PlayerBody>, With<StandIn>)>();
    q.iter(app.world()).count() == 1
}

#[test]
fn the_marker_follows_a_seen_offence_on_the_players_body() {
    let mut app = tests::app(Arc::new(RecordDb::default()));
    app.add_systems(FixedUpdate, mirror_concern::<StandIn>.after(CrimeHostSystems::Concern));
    app.world_mut().spawn(PlayerBody);
    tick(&mut app);
    assert_eq!(
        app.world().resource::<CrimeView>().current.get(&PlayerId::HOST),
        Some(&mw_crime::jurisdiction_id(mw_crime::DEFAULT_JURISDICTION)),
        "no cells: the default jurisdiction"
    );
    assert!(!marked(&mut app), "lawful");
    let attempt = OffenceAttempt {
        offender: PlayerId::HOST,
        kind: RecordId::new(MwOffence::Theft.id()),
        victim: None,
        subject: None,
        item: None,
        arg: 10,
        faction: None,
        victim_aware: false,
        place: PlaceView { worldspace: None, pos: WorldPos::ORIGIN },
        tick: 0,
    };
    let assessment = Assessment {
        jurisdiction: mw_crime::jurisdiction_id(mw_crime::DEFAULT_JURISDICTION),
        seen: true,
        per_witness: Vec::new(),
        reports: ReportPlan::default(),
    };
    app.world_mut().write_message(OffenceAssessed { attempt, assessment });
    tick(&mut app);
    assert!(app.world().resource::<CrimeConcerns>().concerning(PlayerId::HOST));
    assert!(marked(&mut app), "caught offending: the body concerns everyone");
    // `crime.concern.offending_s` 20 s at the test's 60 Hz.
    for _ in 0..1200 {
        tick(&mut app);
    }
    assert!(!marked(&mut app), "the window ended");
}
