//! `IN47c2` headless tests of the game's interact keys (`input.rs` module docs): the controls'
//! per-frame `InteractButtons` latched into each fixed tick's `InteractInput`, the shell's gesture
//! as the command (tap `E`, `Q`, the hold list), Take held on an owned def-less item, a door's tap,
//! the list state back to the controls, a pause closing it, the commit rules and the list lint.

use std::collections::BTreeMap;
use std::sync::Arc;

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use mw_game_core::player::PlayerMode;
use sf_player_bevy::{ButtonEdges, InteractButtons, InteractListOpen};
use mw_interaction::activation::verb;
use mw_player_bevy::{Focus, FocusHit, FocusTarget, PromptExtras};
use sf_interaction::{ChangeOwner, InteractParams, TagId, VERB_SNUFF, VerbDef};
use sf_interaction_bevy::{ActivateCommand, ChangeOwners, ChangeOwnership, InteractionClaims, InteractionSystems, PlayerFocus, TakeOffences};
use sf_records::RecordId;
use sf_script_bevy::sf_script::Handle;
use sf_world::PlacementId;

use crate::input::PLAYER_USER;
use crate::light::{LightFactsTable, LightHook};
use crate::tests::{Nothing, app, tick};
use crate::tests_light::{BASE, CANDLE, candle, candle_facts, light_app, residency, spawn};
use crate::{FurnitureDefs, commit_rules, long_lists};

/// A def-less travel door (the test app's `ex_door_01`).
const DOOR: PlacementId = PlacementId(10);
/// A def-less item with an owner.
const BOTTLE: PlacementId = PlacementId(70);

#[derive(Resource, Default)]
struct Commands(Vec<ActivateCommand>);

fn gather(mut seen: ResMut<Commands>, mut commands: MessageReader<ActivateCommand>) {
    seen.0.extend(commands.read().cloned());
}

fn watch(app: &mut App) {
    app.init_resource::<Commands>().add_systems(FixedUpdate, gather.after(crate::input::commands).before(InteractionSystems::Activate));
}

fn take() -> TagId {
    TagId::of(verb::TAKE)
}

const IDLE: ButtonEdges = ButtonEdges { down: false, pressed: false, released: false };
const TAP: ButtonEdges = ButtonEdges { down: false, pressed: true, released: true };
const PRESS: ButtonEdges = ButtonEdges { down: true, pressed: true, released: false };
const HELD: ButtonEdges = ButtonEdges { down: true, pressed: false, released: false };
const RELEASE: ButtonEdges = ButtonEdges { down: false, pressed: false, released: true };

/// One frame whose controls saw `buttons`, then `ticks` fixed ticks.
fn frame(app: &mut App, buttons: InteractButtons, ticks: usize) {
    *app.world_mut().resource_mut::<InteractButtons>() = buttons;
    app.update();
    tick(app, ticks);
}

fn use_key(edges: ButtonEdges) -> InteractButtons {
    InteractButtons { use_btn: edges, ..InteractButtons::default() }
}

fn secondary_key(edges: ButtonEdges) -> InteractButtons {
    InteractButtons { secondary: edges, ..InteractButtons::default() }
}

/// The verbs of the commands since the last call.
fn drain(app: &mut App) -> Vec<(PlacementId, Option<TagId>)> {
    app.world_mut().resource_mut::<Commands>().0.drain(..).map(|c| (c.target, c.verb)).collect()
}

fn aim(app: &mut App, target: PlacementId, prompt: Option<(&str, &'static str)>) {
    let mut focus = app.world_mut().resource_mut::<Focus>();
    focus.hit = Some(FocusHit { handle: Handle(target.0), distance: 1.0 });
    focus.target = prompt.map(|(record, verb)| FocusTarget {
        handle: Handle(target.0),
        record: record.into(),
        name: "Thing".into(),
        verb: Some(verb.into()),
        distance: 1.0,
        extras: PromptExtras::default(),
    });
}

/// The focused target's prompt as the HUD reads it.
fn shown(app: &App) -> FocusTarget {
    app.world().resource::<Focus>().target.clone().expect("a prompt")
}

fn params(app: &App) -> InteractParams {
    *app.world().resource::<InteractionClaims>().0.params()
}

/// A resident lit carryable candle, aimed at.
fn candle_app() -> App {
    let mut app = light_app();
    let facts = mw_interaction::LightFacts { carryable: true, ..candle_facts() };
    app.insert_resource(LightFactsTable(Arc::new([(BASE.to_owned(), facts)].into_iter().collect())));
    watch(&mut app);
    let hook = LightHook(Arc::new(Nothing));
    let p = candle();
    spawn(&mut app, &hook, &p);
    residency(&mut app, &hook, &p, true);
    tick(&mut app, 1);
    aim(&mut app, CANDLE, None);
    frame(&mut app, InteractButtons::default(), 1);
    app
}

#[test]
fn a_tap_of_e_takes_the_candle_and_q_snuffs_it() {
    let mut app = candle_app();
    let verbs: Vec<TagId> = app.world().resource::<PlayerFocus>().get(PLAYER_USER).expect("focus").verbs().iter().map(|c| c.verb).collect();
    assert_eq!(verbs, [take(), VERB_SNUFF]);
    // A frame with no fixed tick keeps the tap for the next one.
    frame(&mut app, use_key(TAP), 0);
    assert!(drain(&mut app).is_empty());
    tick(&mut app, 2);
    assert_eq!(drain(&mut app), [(CANDLE, Some(take()))]);
    frame(&mut app, secondary_key(TAP), 1);
    assert_eq!(drain(&mut app), [(CANDLE, Some(VERB_SNUFF))]);
}

#[test]
fn holding_e_opens_the_list_and_release_runs_the_highlighted_row() {
    let mut app = candle_app();
    let hold = usize::try_from(params(&app).focus_hold_ticks()).expect("ticks fit");
    frame(&mut app, use_key(PRESS), 1);
    frame(&mut app, use_key(HELD), hold);
    assert!(app.world().resource::<PlayerFocus>().get(PLAYER_USER).is_some_and(sf_interaction_bevy::FocusState::list_open));
    app.update();
    assert!(app.world().resource::<InteractListOpen>().0, "the controls' list keys stay dead");
    // Two nexts: none, take, snuff.
    for _ in 0..2 {
        frame(&mut app, InteractButtons { use_btn: HELD, scroll: 1, ..InteractButtons::default() }, 1);
    }
    assert!(drain(&mut app).is_empty(), "nothing runs before the release");
    frame(&mut app, use_key(RELEASE), 1);
    assert_eq!(drain(&mut app), [(CANDLE, Some(VERB_SNUFF))]);
    assert!(!app.world().resource::<PlayerFocus>().get(PLAYER_USER).is_some_and(sf_interaction_bevy::FocusState::list_open));
}

/// `IN47d`: a lit carryable candle prompts Take on E and Snuff on Q, tagged `lit`; holding E lists
/// both rows in order, highlight none, and scrolling moves the highlight.
#[test]
fn the_candle_prompts_take_and_snuff_and_lists_both() {
    let mut app = candle_app();
    aim(&mut app, CANDLE, Some((BASE, "Take")));
    frame(&mut app, InteractButtons::default(), 1);
    app.update();
    let t = shown(&app);
    assert_eq!((t.verb.as_deref(), t.extras.secondary.as_deref(), t.extras.commit), (Some("Take"), Some("Snuff"), false));
    assert_eq!((t.extras.state.as_slice(), t.extras.rows.is_empty(), t.extras.commit_progress), (&["lit"][..], true, None));

    let hold = usize::try_from(params(&app).focus_hold_ticks()).expect("ticks fit");
    frame(&mut app, use_key(PRESS), 1);
    frame(&mut app, use_key(HELD), hold);
    app.update();
    let t = shown(&app);
    assert_eq!((t.extras.rows.as_slice(), t.extras.highlight), (&["Take".into(), "Snuff".into()][..], None), "rows in order, highlight none");
    frame(&mut app, InteractButtons { use_btn: HELD, scroll: 1, ..InteractButtons::default() }, 1);
    app.update();
    assert_eq!(shown(&app).extras.highlight, Some(0));
}

/// `IN47d`: an owned candle taps Snuff and holds Take on Q (the ring fills while Q is down); an
/// owned def-less item shows its name alone with Take on Q.
#[test]
fn an_owned_candle_prompts_snuff_and_a_held_take() {
    let mut app = candle_app();
    let ownership = ChangeOwnership { owner: Some(ChangeOwner::Group(TagId::of("census"))), home: None };
    app.world_mut().resource_mut::<ChangeOwners>().insert(CANDLE, ownership);
    aim(&mut app, CANDLE, Some((BASE, "Take")));
    frame(&mut app, InteractButtons::default(), 1);
    app.update();
    let t = shown(&app);
    assert_eq!((t.verb.as_deref(), t.extras.secondary.as_deref(), t.extras.commit), (Some("Snuff"), Some("Take"), true));
    assert_eq!(t.extras.state, ["lit", "owned"]);
    let commit = usize::try_from(params(&app).focus_commit_hold_ticks()).expect("ticks fit");
    frame(&mut app, secondary_key(PRESS), 1);
    frame(&mut app, secondary_key(HELD), commit / 2);
    app.update();
    assert!(shown(&app).extras.commit_progress.is_some_and(|p| p > 0.0 && p < 1.0), "{:?}", shown(&app).extras);

    let mut app = crate::tests::app();
    app.world_mut().resource_mut::<ChangeOwners>().insert(BOTTLE, ownership);
    aim(&mut app, BOTTLE, Some(("misc_com_bottle_01", "Take")));
    frame(&mut app, InteractButtons::default(), 1);
    app.update();
    let t = shown(&app);
    // Its Carry (IN-CARRY-KEYS) takes E: the verb id without loaded data, the HUD localizes it.
    assert_eq!((t.verb.as_deref(), t.extras.secondary.as_deref(), t.extras.commit, t.name.as_str()), (Some("carry"), Some("Take"), true, "Thing"));
}

#[test]
fn a_pause_closes_the_list_without_a_choice() {
    let mut app = candle_app();
    let hold = usize::try_from(params(&app).focus_hold_ticks()).expect("ticks fit");
    frame(&mut app, use_key(PRESS), 1);
    frame(&mut app, use_key(HELD), hold);
    frame(&mut app, InteractButtons { use_btn: HELD, scroll: 1, ..InteractButtons::default() }, 1);
    app.insert_resource(PlayerMode { on: true, paused: true, body: None, last_ground: None });
    frame(&mut app, use_key(HELD), 1);
    assert!(!app.world().resource::<PlayerFocus>().get(PLAYER_USER).is_some_and(sf_interaction_bevy::FocusState::list_open));
    app.world_mut().resource_mut::<PlayerMode>().paused = false;
    frame(&mut app, use_key(RELEASE), 1);
    assert!(drain(&mut app).is_empty(), "the paused list ran {:?}", app.world().resource::<Commands>().0);
}

#[test]
fn an_owned_def_less_item_takes_only_on_a_held_q() {
    let mut app = app();
    watch(&mut app);
    let ownership = ChangeOwnership { owner: Some(ChangeOwner::Group(TagId::of("census"))), home: None };
    app.world_mut().resource_mut::<ChangeOwners>().insert(BOTTLE, ownership);
    aim(&mut app, BOTTLE, Some(("misc_com_bottle_01", "Take")));
    frame(&mut app, InteractButtons::default(), 1);
    frame(&mut app, use_key(TAP), 1);
    assert!(drain(&mut app).is_empty(), "a tap of E took an owned item");
    let commit = usize::try_from(params(&app).focus_commit_hold_ticks()).expect("ticks fit");
    frame(&mut app, secondary_key(PRESS), 1);
    frame(&mut app, secondary_key(HELD), commit / 2);
    frame(&mut app, secondary_key(RELEASE), 1);
    assert!(drain(&mut app).is_empty(), "an early release took it");
    frame(&mut app, secondary_key(PRESS), 1);
    frame(&mut app, secondary_key(HELD), commit + 1);
    assert_eq!(drain(&mut app), [(BOTTLE, None)], "the held Q takes it once (its primary use)");
}

/// The crime rule's answer ([`TakeOffences`]) is what the prompt and the hold go by, from the first tick on the target:
/// a tap never takes it. An owned container says so though opening it is no theft, an owned door does not.
#[test]
fn an_owned_item_is_held_from_the_first_tick() {
    let mut app = app();
    watch(&mut app);
    let ownership = ChangeOwnership { owner: Some(ChangeOwner::Group(TagId::of("census"))), home: None };
    app.world_mut().resource_mut::<ChangeOwners>().insert(BOTTLE, ownership);
    app.insert_resource(TakeOffences::default());
    let state = |app: &mut App, record: &str, verb: &'static str| {
        aim(app, BOTTLE, Some((record, verb)));
        frame(app, InteractButtons::default(), 1);
        app.update();
        (app.world().resource::<PlayerFocus>().get(PLAYER_USER).unwrap().slots().secondary_commit, shown(app).extras.state)
    };
    assert_eq!(state(&mut app, "misc_com_bottle_01", "Take"), (false, vec![]), "its owner lets the player take it");
    app.insert_resource(TakeOffences([(PLAYER_USER, BOTTLE)].into()));
    app.world_mut().resource_mut::<PlayerFocus>().remove(PLAYER_USER);
    aim(&mut app, BOTTLE, Some(("misc_com_bottle_01", "Take")));
    frame(&mut app, use_key(TAP), 1);
    assert_eq!(drain(&mut app).iter().filter(|(_, v)| v.is_none()).count(), 0, "the first tick's tap took it");
    assert_eq!(state(&mut app, "misc_com_bottle_01", "Take"), (true, vec!["owned"]));
    app.insert_resource(crate::input::ContainerRecords(Arc::new([RecordId::new("test_chest")].into())));
    assert_eq!(state(&mut app, "test_chest", "Open"), (false, vec!["owned"]));
    assert_eq!(state(&mut app, "test_door", "Open"), (false, vec![]));
}

#[test]
fn a_tap_still_opens_a_def_less_door() {
    let mut app = app();
    watch(&mut app);
    aim(&mut app, DOOR, Some(("ex_door_01", "Open")));
    frame(&mut app, InteractButtons::default(), 1);
    frame(&mut app, use_key(PRESS), 1);
    assert!(drain(&mut app).is_empty(), "the tap acts on release");
    frame(&mut app, use_key(RELEASE), 1);
    assert_eq!(drain(&mut app), [(DOOR, None)]);
    frame(&mut app, use_key(IDLE), 3);
    assert!(drain(&mut app).is_empty());
}

#[test]
fn take_is_held_on_owned_targets_and_long_lists_are_found() {
    let rules = commit_rules();
    assert!(rules.required(take(), true));
    assert!(!rules.required(take(), false));
    // Reading an owned book takes nothing: no hold (its page's Take is the theft).
    assert!(!rules.required(TagId::of(verb::READ), true));
    assert!(!rules.required(TagId::of(verb::READ), false));
    assert!(!rules.required(VERB_SNUFF, true));
    assert!(!rules.required(TagId::of(verb::OPEN), true));

    let params = InteractParams::default();
    let light = mw_interaction::light_interactable(&RecordId::new(BASE), &mw_interaction::LightFacts { carryable: true, ..candle_facts() }, glam::Vec3::ZERO, true)
        .expect("a candle def");
    let mut long = light.clone();
    long.id = RecordId::new("long_list");
    let extra = usize::from(params.focus_list_warn_rows) + 1 - sf_interaction::list_rows(&long);
    for i in 0..extra {
        long.verbs.push(VerbDef { verb: TagId::of(&format!("verb_{i}")), ..long.verbs[0].clone() });
    }
    let defs = FurnitureDefs(BTreeMap::from([(light.id.clone(), Arc::new(light)), (long.id.clone(), Arc::new(long))]));
    assert_eq!(long_lists(&defs, &params), [&RecordId::new("long_list")]);
}

/// BG-105 (IN47h): with the list open, mouse travel picks the row it points at through the
/// latch: a row and a half down from none is the second row (Snuff); release runs it.
#[test]
fn mouse_travel_over_the_open_list_picks_the_row_it_points_at() {
    let mut app = candle_app();
    let hold = usize::try_from(params(&app).focus_hold_ticks()).expect("ticks fit");
    frame(&mut app, use_key(PRESS), 1);
    frame(&mut app, use_key(HELD), hold);
    let px = 1.5 * params(&app).focus_point_px_per_row;
    frame(&mut app, InteractButtons { use_btn: HELD, point_mouse_px: px, ..InteractButtons::default() }, 1);
    let highlight = app.world().resource::<PlayerFocus>().get(PLAYER_USER).and_then(sf_interaction_bevy::FocusState::highlight);
    assert_eq!(highlight, Some(1), "rows: Take, Snuff");
    frame(&mut app, use_key(RELEASE), 1);
    assert_eq!(drain(&mut app), [(CANDLE, Some(VERB_SNUFF))]);
}
