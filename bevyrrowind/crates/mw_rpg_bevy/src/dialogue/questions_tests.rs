//! Scripts that ask the player something, over made-up records: from the run that asks to the run that reads the button.

#![allow(clippy::float_cmp)] // whole counts

use std::time::Duration;

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_time::TimeUpdateStrategy;
use sf_ui_bevy::{MessageBoxAnswer, MessageBoxes};
use sf_world_bevy::FadeTransition;
use tes3::esp::{MiscItem, Script};

use super::questions::choose;
use super::script_rest_tests::{app, console, records, runs};
use super::{GlobalScripts, Rpg, id};

/// Asks once, then writes the button's number, from 1, into the global `out`.
fn asks(text: &str, out: &str) -> String {
    format!(
        "short asked\nshort b\nif ( asked == 0 )\nset asked to 1\nMessageBox \"{text}\" \"A\" \"B\" \"C\"\nendif\n\
         set b to GetButtonPressed\nif ( b != -1 )\nset {out} to {out} * 10 + b + 1\nendif"
    )
}

fn frames(app: &mut App, n: usize) {
    (0..n).for_each(|_| app.update());
}

fn global(app: &App, name: &str) -> f32 {
    app.world().resource::<Rpg>().state.globals.get(&id(name)).copied().unwrap_or(0.0)
}

/// The box on screen and how many wait behind it.
fn up(app: &App) -> Option<(u64, String, usize)> {
    let boxes = &app.world().resource::<MessageBoxes>().0;
    boxes.current().map(|b| (b.id.0, b.text.clone(), boxes.pending()))
}

/// A global, a placed thing and a carried one ask in the same tick; whatever the order, each reads its own button, once.
#[test]
fn each_asker_gets_its_own_answer() {
    for rest in [true, false] {
        let mut db = records(&[("q_thing", &asks("Thing?", "beat"))], &[("q_glob", &asks("Global?", "tally"))]);
        let src = db.add_source("more", &[]);
        let text = format!("Begin q_charm\n{}\nEnd\n", asks("Charm?", "still"));
        db.define(src, id("q_charm"), Script { id: "q_charm".into(), text, ..Default::default() }).unwrap();
        db.define(src, id("q_charm"), MiscItem { id: "q_charm".into(), script: "q_charm".into(), ..Default::default() }).unwrap();
        let mut app = app(db, rest);
        console(&mut app, "player->AddItem \"q_charm\" 1");
        frames(&mut app, 5);
        for left in (0..3).rev() {
            let (_, text, waiting) = up(&app).expect("a box");
            assert_eq!(waiting, left);
            let index = ["Global?", "Thing?", "Charm?"].iter().position(|t| *t == text).unwrap();
            assert!(choose(&mut app, index));
            frames(&mut app, 4);
        }
        assert_eq!(["tally", "beat", "still"].map(|g| global(&app, g)), [1.0, 2.0, 3.0], "rest {rest}");
        assert_eq!(up(&app), None);
    }
}

/// While the box is up its script sleeps; the answer wakes it in the next tick.
#[test]
fn a_sleeping_asker_hears_the_answer_in_the_next_tick() {
    let mut app = app(records(&[("q_thing", &asks("Pull?", "tally"))], &[]), true);
    frames(&mut app, 6);
    for _ in 0..50 {
        app.update();
        assert_eq!(runs(&app), 0, "nothing to hear yet");
    }
    assert!(choose(&mut app, 2));
    app.update();
    assert_eq!(global(&app, "tally"), 0.0, "this frame's tick was before the choice was heard");
    app.update();
    assert_eq!((runs(&app), global(&app, "tally")), (1, 3.0));
}

const EVERY_TICK: &str = "short b\nset b to GetButtonPressed\nif ( b != -1 )\nset tally to tally * 10 + b + 1\nendif\n\
    if ( tally == 0 )\nMessageBox \"Now?\" \"A\" \"B\"\nendif";

/// One box, always the same, and its answer is heard, however many ticks a frame has. `Rpg` counts as changed in none.
#[test]
fn a_script_asking_every_tick_has_one_box() {
    #[derive(Resource, Default)]
    struct Changes(u32);
    for frame_ms in [4, 17, 60] {
        let mut app = app(records(&[("q_thing", EVERY_TICK)], &[]), true);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(frame_ms)))
            .init_resource::<Changes>()
            .add_systems(Last, |rpg: Res<Rpg>, mut n: ResMut<Changes>| n.0 += u32::from(rpg.is_changed()));
        frames(&mut app, 12);
        let first = up(&app);
        assert_eq!(first.as_ref().map(|b| (b.1.as_str(), b.2)), Some(("Now?", 0)), "{frame_ms} ms");
        app.world_mut().resource_mut::<Changes>().0 = 0;
        frames(&mut app, 100);
        assert_eq!(up(&app), first, "{frame_ms} ms");
        assert_eq!(app.world().resource::<Changes>().0, 0, "{frame_ms} ms: a box that is up changes nothing");
        assert!(choose(&mut app, 1));
        frames(&mut app, 12);
        assert_eq!((global(&app, "tally"), up(&app)), (2.0, None), "{frame_ms} ms");
    }
}

/// Another question of the same script takes the place of the one that is up; a click on the old one is nobody's.
#[test]
fn an_answer_to_a_replaced_box_is_nobodys() {
    let text = "short b\nshort last\nset b to GetButtonPressed\nif ( b != -1 )\nset tally to b + 1\nendif\n\
        if ( flag != last )\nset last to flag\nMessageBox \"Number %g?\" flag \"A\" \"B\"\nendif";
    let mut app = app(records(&[("q_thing", text)], &[]), true);
    let mut ids = Vec::new();
    for n in 1..=2 {
        console(&mut app, &format!("set flag to {n}"));
        frames(&mut app, 3);
        let (box_id, text, waiting) = up(&app).expect("a box");
        assert_eq!((text, waiting), (format!("Number {n}?"), 0));
        ids.push(box_id);
    }
    let old = sf_ui::MessageBoxChoice { id: sf_ui::MessageBoxId(ids[0]), index: 1 };
    app.world_mut().write_message(MessageBoxAnswer(old));
    frames(&mut app, 3);
    assert_eq!(global(&app, "tally"), 0.0);
    assert!(choose(&mut app, 0));
    frames(&mut app, 3);
    assert_eq!(global(&app, "tally"), 1.0);
}

/// It says something and stops: the box stays, its one button is Back's too, and its answer waits for nobody.
#[test]
fn an_info_box_outlives_its_script() {
    let mut app = app(records(&[], &[("q_info", "MessageBox \"It is done.\" \"OK\"\nStopScript q_info")]), true);
    frames(&mut app, 10);
    assert_eq!(up(&app).map(|b| (b.1, b.2)), Some(("It is done.".to_owned(), 0)));
    assert_eq!(app.world().resource::<MessageBoxes>().0.current().unwrap().cancel, Some(0));
    assert!(choose(&mut app, 0));
    frames(&mut app, 3);
    let questions = &app.world().resource::<GlobalScripts>().questions;
    assert!(questions.open().is_empty() && questions.answers().is_empty(), "{questions:?}");
}

/// The box and the unread answer of the game before a load are not the loaded game's.
#[test]
fn nothing_is_asked_after_a_load() {
    for answered in [false, true] {
        let mut app = app(records(&[("q_thing", &asks("Pull?", "tally"))], &[]), true);
        frames(&mut app, 5);
        let (old, ..) = up(&app).expect("a box");
        app.world_mut().resource_scope(|world, mut scripts: Mut<GlobalScripts>| {
            if answered {
                scripts.answer(old, 0);
                assert_eq!(scripts.questions.answers().len(), 1);
            }
            let mut rpg = world.resource_mut::<Rpg>();
            let save = scripts.snapshot(&rpg);
            scripts.load(&save, &mut rpg);
            assert!(scripts.questions.open().is_empty() && scripts.questions.answers().is_empty());
        });
        // The load drops the box too (`mw_saves_bevy`); a click it had taken before comes late.
        assert!(choose(&mut app, 0));
        frames(&mut app, 5);
        assert_eq!((global(&app, "tally"), up(&app)), (0.0, None), "answered {answered}");
    }
}

/// Nobody answers a box behind the black of a load: it comes up when the picture is back.
#[test]
fn a_box_waits_for_the_end_of_a_fade() {
    let mut app = app(records(&[("q_thing", &asks("Pull?", "tally"))], &[]), true);
    app.insert_resource(FadeTransition::begun());
    assert!(app.world().resource::<FadeTransition>().is_active());
    frames(&mut app, 6);
    assert_eq!(up(&app), None);
    assert!(app.world().resource::<GlobalScripts>().questions.is_due(), "asked, and waiting");
    app.insert_resource(FadeTransition::default());
    frames(&mut app, 2);
    assert!(up(&app).is_some());
}

/// A script that cannot finish (a call of it does not run yet) hears no answer. One that asks again as long as it reads -1, or
/// in every tick before it reads, must not bring its box back at every choice: the player could never leave it.
#[test]
fn a_box_nobody_hears_does_not_come_back_for_ever() {
    let reads_first = "short b\nset b to GetButtonPressed\nif ( b == -1 )\nMessageBox \"Pay?\" \"Yes\" \"No\"\n\
        elseif ( GetWeaponDrawn == 1 )\nset b to 0\nendif";
    let asks_first = "short b\nMessageBox \"Pay?\" \"Yes\" \"No\"\nset b to GetButtonPressed\n\
        if ( GetWeaponDrawn == 1 )\nset b to 0\nendif";
    for text in [reads_first, asks_first] {
        let mut app = app(records(&[("q_thing", text)], &[]), true);
        frames(&mut app, 4);
        assert_eq!(up(&app).expect("a box").2, 0);
        assert!(choose(&mut app, 1));
        for _ in 0..20 {
            app.update();
            assert_eq!(up(&app), None, "{text}");
        }
    }
}

/// One that asks now and then is shown every time, though nobody read the last answer.
#[test]
fn a_script_that_cannot_finish_may_ask_later_again() {
    let text = "short t\nset t to t + 1\nif ( t == 2 )\nMessageBox \"Locked.\" \"OK\"\nendif\n\
        if ( t == 20 )\nMessageBox \"Locked.\" \"OK\"\nendif\nif ( GetWeaponDrawn == 1 )\nendif";
    let mut app = app(records(&[("q_thing", text)], &[]), true);
    frames(&mut app, 6);
    assert!(choose(&mut app, 0));
    frames(&mut app, 4);
    assert_eq!(up(&app), None);
    frames(&mut app, 20);
    assert!(up(&app).is_some());
}
