//! `LW15b` headless test over the real install (skipped without one): a Balmora guard's `GoToJail` zeroes the bounty
//! and holds the sentence; once the guard's window closed (`JailDue`) the player travels to Hlaalu's closest prison
//! marker, the scene runs, two days pass on the game calendar, `GetPCInJail` is cleared and the sentence is gone; a
//! saved sentence begins again after a load and sets `GetPCInJail` again.

use bevy_app::{App, Update};
use mw_game_core::doors::DoorUser;
use mw_rpg_bevy::dialogue::crime_hooks::{JailDue, JailStatus, MwCrimeScriptCall};
use sf_crime_bevy::{CrimeSentences, crime_load, crime_save};
use sf_rpg::rules::DialogueTick;
use sf_tunables_bevy::{SetBy, SetTunable};
use sf_world_bevy::StartTravel;

use super::*;
use crate::bounty::MwJurisdictions;
use crate::tests_bounty::{app as bounty_app, go_to, guard_saw_theft, stat, ticks};

fn j(s: &str) -> sf_crime::JurisdictionId {
    mw_crime::jurisdiction_id(s)
}

#[derive(Resource, Default)]
struct Seen {
    travel: Vec<StartTravel>,
    status: Vec<bool>,
}

#[allow(clippy::needless_pass_by_value)]
fn gather(mut seen: ResMut<Seen>, mut travel: MessageReader<StartTravel>, mut status: MessageReader<JailStatus>) {
    seen.travel.extend(travel.read().cloned());
    seen.status.extend(status.read().map(|s| s.in_jail));
}

fn day(app: &App) -> u32 {
    app.world().resource::<Rpg>().game_time().day
}

fn jailed(app: &App) -> bool {
    app.world().resource::<CrimeSentences>().in_jail(PlayerId::HOST)
}

/// Reachability for the jail half of owner check LW-8 (Balmora).
#[test]
fn a_balmora_jail_travels_to_the_prison_passes_the_days_and_releases() {
    let Some(db) = tests::install_db() else { return };
    let db = Arc::new(db);
    let mut app = bounty_app(db.clone());
    app.insert_resource(Rpg::new(db.clone()).expect("an Rpg over the install"))
        .init_resource::<Seen>()
        .add_systems(Update, gather.after(jail::begin_jail));
    app.world_mut().spawn(DoorUser);
    // A 3 s scene: 180 ticks at the test's 60 Hz.
    app.world_mut().write_message(SetTunable::new("crime.jail.scene_s", "3", SetBy::Console));
    ticks(&mut app, 2);

    go_to(&mut app, "hlaalu");
    guard_saw_theft(&mut app, "hlaalu", 250);
    assert_eq!(stat(&mut app, "bounty"), 250);
    let before = day(&app);

    // The guard's `GoToJail`: bounty 0 and the sentence (250 / iDaysinPrisonMod 100 = 2 days) at once.
    app.world_mut().write_message(MwCrimeScriptCall {
        player: PlayerId::HOST,
        speaker: None,
        script: mw_crime::MwCrimeScript::GoToJail,
        tick: DialogueTick(0),
    });
    ticks(&mut app, 3);
    assert_eq!(stat(&mut app, "bounty"), 0);
    assert!(jailed(&app));
    let sentence = app.world().resource::<CrimeSentences>().get(PlayerId::HOST).expect("held").clone();
    assert_eq!((sentence.sentence.days, sentence.scene_left), (2, None), "waits for the window to close");
    assert!(app.world().resource::<Seen>().travel.is_empty(), "no travel before the window closed");

    // A save while the guard's window is still open: the sentence is in it.
    let save = crime_save(app.world()).expect("a crime section");

    // The window closed: travel to Hlaalu's closest prison marker, the scene begins there.
    app.world_mut().write_message(JailDue { player: PlayerId::HOST, speaker: None });
    ticks(&mut app, 2);
    let place = app.world().resource::<CrimeView>().players[0].place.clone();
    let marker = app.world().resource::<MwJurisdictions>().0.jail_for(&j("hlaalu"), &place).cloned().expect("a Hlaalu jail");
    let travel = app.world().resource::<Seen>().travel.clone();
    assert_eq!(travel.len(), 1, "one travel");
    assert_eq!(Some(&travel[0].to.worldspace), marker.place.worldspace.as_ref(), "into the prison marker's cell");
    let serving = app.world().resource::<CrimeSentences>().get(PlayerId::HOST).expect("still held").clone();
    assert!(serving.scene_left.is_some(), "the scene runs");
    assert_eq!(serving.sentence.release_place, marker.place, "released at the marker");

    ticks(&mut app, 200);
    assert!(!jailed(&app), "served");
    assert_eq!(day(&app), before + 2, "two days passed on the calendar");
    assert_eq!(app.world().resource::<Seen>().status, vec![false], "GetPCInJail cleared at release");
    assert_eq!(stat(&mut app, "bounty"), 0);

    // The save from before: the sentence is held again and begins at once, GetPCInJail set again.
    crime_load(app.world_mut(), save);
    ticks(&mut app, 2);
    assert!(app.world().resource::<CrimeSentences>().get(PlayerId::HOST).is_some_and(|s| s.resumed && s.scene_left.is_some()));
    assert_eq!(app.world().resource::<Seen>().status, vec![false, true]);
    assert_eq!(app.world().resource::<Seen>().travel.len(), 1, "a resumed sentence does not travel");
}
