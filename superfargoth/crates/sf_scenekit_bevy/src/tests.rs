use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};
use bevy_ui_widgets::{Activate, SliderValue, ValueChange};
use sf_scenekit::{Answer, Kit, KitValue};
use sf_tunables_bevy::sf_tunables::{Def, def};
use sf_tunables_bevy::{SetBy, Tunables, TunablesAppExt};

use crate::*;

const POISE: Def<f32> = def!(float "test.kit.poise" = 120.0).range(0.0, 400.0);
const FLAG: Def<bool> = def!(bool "test.kit.flag" = false);
const MODE: Def<&'static str> = def!(choice "test.kit.mode" = "low").choices(&["low", "high"]);

const KIT: &str = r#"Kit(
  title: "Test lab",
  sections: [
    ( name: "Main", rows: [
      Slider( id: "poise", label: "Poise", tunable: "test.kit.poise", min: 0, max: 400, step: 10 ),
      Toggle( id: "flag", label: "Flag", tunable: "test.kit.flag", key: "Alt+1" ),
      Choice( id: "mode", label: "Mode", tunable: "test.kit.mode", options: ["low", "high"] ),
      Button( id: "boss", label: "Mark boss", action: "boss", key: "Alt+2" ),
    ]),
    ( name: "Look", rows: [
      Ab( id: "ab", label: "Flag A/B", tunable: "test.kit.flag", a: ( value: "true", label: "new" ), b: ( value: "false", label: "stock" ) ),
      Readout( id: "count", label: "Boss marks", action: "count" ),
    ]),
  ],
  checks: [ ( id: "T-1", look_for: "the dummy", questions: ["Does it react?", "Does it fall?"] ) ],
)"#;

/// The boss action's count (a scene's own state).
#[derive(Resource, Default)]
struct Marks(u32);

/// A game's player-controls pause.
#[derive(Resource, Default)]
struct Paused(bool);

/// Whether the game has a menu open.
#[derive(Resource, Default)]
struct Menu(bool);

fn app() -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins).init_resource::<ButtonInput<KeyCode>>().init_resource::<Marks>().init_resource::<Paused>().init_resource::<Menu>();
    app.register_tunables(&[&POISE, &FLAG, &MODE]);
    app.insert_resource(ActiveKit { scene: "level-test".into(), kit: Kit::parse(KIT).unwrap() });
    app.insert_resource(ControlsPause {
        get: |w| w.get_resource::<Paused>().map(|p| p.0),
        set: |w, p| w.resource_mut::<Paused>().0 = p,
        menu: |w| w.resource::<Menu>().0,
    });
    app.add_plugins(ScenekitPlugin);
    app.kit_action("boss", |world, _| {
        world.resource_mut::<Marks>().0 += 1;
        format!("boss marked ({})", world.resource::<Marks>().0)
    })
    .kit_value("count", |world| Some(KitValue::Float(f64::from(world.resource::<Marks>().0))));
    app.world_mut().spawn((Window::default(), PrimaryWindow, CursorOptions { visible: false, grab_mode: CursorGrabMode::Locked, ..CursorOptions::default() }));
    app.update();
    app
}

fn tunable(app: &App, name: &str) -> String {
    let t = app.world().resource::<Tunables>();
    t.get(t.id(name).unwrap()).to_string()
}

fn count<C: Component>(app: &mut App) -> usize {
    app.world_mut().query::<&C>().iter(app.world()).count()
}

fn find_button(app: &mut App, want: &KitButton) -> Entity {
    let mut q = app.world_mut().query::<(Entity, &KitButton)>();
    q.iter(app.world()).find(|(_, b)| *b == want).map_or_else(|| panic!("no button {want:?}"), |(e, _)| e)
}

fn tap(app: &mut App, keys: &[KeyCode]) {
    let mut input = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    for k in keys {
        input.press(*k);
    }
    app.update();
    let mut input = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    for k in keys {
        input.release(*k);
    }
    input.clear();
    app.update();
}

fn toast(app: &App) -> String {
    app.world().resource::<KitToast>().text.clone()
}

/// TK-3: the open panel spawns one widget per row of the tab; a slider change writes the tunable
/// and posts one toast; a console set moves the widget; a drag is not pulled back.
#[test]
fn the_panel_builds_rows_and_binds_them_both_ways() {
    let mut app = app();
    assert_eq!(count::<KitPanelRoot>(&mut app), 0, "closed: no panel nodes");
    set_open(app.world_mut(), true);
    app.update();
    assert_eq!(count::<KitRowNode>(&mut app), 4, "the Main tab's four rows");
    let slider = {
        let mut q = app.world_mut().query::<(Entity, &KitSlider)>();
        q.iter(app.world()).next().map(|(e, _)| e).expect("a slider")
    };
    app.update();
    assert!((app.world().get::<SliderValue>(slider).unwrap().0 - 120.0).abs() < 1e-4, "the slider shows the tunable");

    app.world_mut().trigger(ValueChange { source: slider, value: 151.0_f32, is_final: true });
    app.update();
    assert_eq!(tunable(&app, "test.kit.poise"), "150", "snapped to the step and written");
    assert_eq!(toast(&app), "Poise: 120 -> 150");
    app.update();
    assert!((app.world().get::<SliderValue>(slider).unwrap().0 - 150.0).abs() < 1e-4, "the drag is not pulled back");

    {
        let mut t = app.world_mut().resource_mut::<Tunables>();
        let id = t.id("test.kit.poise").unwrap();
        t.set_text_by(id, "300", SetBy::Console).unwrap();
    }
    app.update();
    assert!((app.world().get::<SliderValue>(slider).unwrap().0 - 300.0).abs() < 1e-4, "a console set moves the slider");
    let shown: Vec<String> = app.world_mut().query::<(&KitValueText, &Text)>().iter(app.world()).filter(|(k, _)| k.0 == "poise").map(|(_, t)| t.0.clone()).collect();
    assert_eq!(shown, ["300"]);

    // A switch and an option by click.
    let flag = find_button(&mut app, &KitButton::Row { row: "flag".into(), value: None });
    app.world_mut().trigger(Activate { entity: flag });
    app.update();
    assert_eq!((tunable(&app, "test.kit.flag"), toast(&app)), ("on".to_owned(), "Flag: OFF -> ON".to_owned()));
    let high = find_button(&mut app, &KitButton::Row { row: "mode".into(), value: Some(KitValue::Index(1)) });
    app.world_mut().trigger(Activate { entity: high });
    app.update();
    assert_eq!((tunable(&app, "test.kit.mode"), toast(&app)), ("high".to_owned(), "Mode: low -> high".to_owned()));

    // Reset peels the console layer of the tab's tunables.
    let reset = find_button(&mut app, &KitButton::Reset(0));
    app.world_mut().trigger(Activate { entity: reset });
    app.update();
    assert_eq!((tunable(&app, "test.kit.poise"), tunable(&app, "test.kit.mode")), ("120".to_owned(), "low".to_owned()));
}

/// TK-4: the chord opens (controls paused, cursor free), a second press restores the prior pause,
/// also when it was already on; Esc closes.
#[test]
fn the_chord_pauses_the_controls_and_restores_them() {
    let mut app = app();
    let cursor = |app: &mut App| {
        let c = app.world_mut().query::<&CursorOptions>().single(app.world()).unwrap().clone();
        (c.visible, c.grab_mode)
    };
    tap(&mut app, &[KeyCode::ControlLeft, KeyCode::Backspace]);
    assert!(app.world().resource::<KitPanel>().open && app.world().resource::<Paused>().0);
    assert_eq!(cursor(&mut app), (true, CursorGrabMode::None));
    assert_eq!(count::<KitPanelRoot>(&mut app), 1);
    tap(&mut app, &[KeyCode::ControlLeft, KeyCode::Backspace]);
    assert!(!app.world().resource::<KitPanel>().open && !app.world().resource::<Paused>().0);
    assert_eq!(cursor(&mut app), (false, CursorGrabMode::Locked), "the cursor as it was");
    assert_eq!(count::<KitPanelRoot>(&mut app), 0);

    app.world_mut().resource_mut::<Paused>().0 = true;
    tap(&mut app, &[KeyCode::ControlLeft, KeyCode::Backspace]);
    tap(&mut app, &[KeyCode::Escape]);
    assert!(!app.world().resource::<KitPanel>().open, "Esc closes");
    assert!(app.world().resource::<Paused>().0, "a pause that was there stays");
    tap(&mut app, &[KeyCode::Backspace]);
    assert!(!app.world().resource::<KitPanel>().open, "Backspace alone does nothing");
}

/// A menu that ends under the open panel takes its pause along, one that opens there keeps it.
#[test]
fn a_menus_pause_ends_with_the_menu_also_under_the_panel() {
    let mut app = app();
    let menu = |app: &mut App, open: bool| {
        app.world_mut().resource_mut::<Menu>().0 = open;
        app.world_mut().resource_mut::<Paused>().0 = open;
    };
    menu(&mut app, true);
    set_open(app.world_mut(), true);
    menu(&mut app, false);
    set_open(app.world_mut(), false);
    assert!(!app.world().resource::<Paused>().0, "the player can move");
    set_open(app.world_mut(), true);
    menu(&mut app, true);
    set_open(app.world_mut(), false);
    assert!(app.world().resource::<Paused>().0, "the menu is still there");
}

/// TK-5: a change shows its toast for `scenekit.toast_s`, then it clears; the line is one line.
#[test]
fn the_toast_shows_then_clears_and_the_line_is_one_line() {
    let mut app = app();
    {
        let mut t = app.world_mut().resource_mut::<Tunables>();
        let id = t.id(sf_scenekit::TOAST_S.name()).unwrap();
        t.set_text_by(id, "0.5", SetBy::Console).unwrap();
    }
    app.update();
    press(app.world_mut(), "flag", None).unwrap();
    app.update();
    let toast_text = |app: &mut App| {
        let mut q = app.world_mut().query_filtered::<(&Text, &Node), With<KitToastText>>();
        q.single(app.world()).map(|(t, n)| (t.0.clone(), n.display)).unwrap()
    };
    assert_eq!(toast_text(&mut app), ("Flag: OFF -> ON".to_owned(), Display::Flex));
    let line = app.world_mut().query_filtered::<&Text, With<KitLineText>>().single(app.world()).unwrap().0.clone();
    assert!(!line.contains('\n') && line.starts_with("Test lab  |  Ctrl+Backspace: panel  |  Alt+1 Flag  Alt+2 Mark boss"), "{line}");
    std::thread::sleep(std::time::Duration::from_millis(600));
    app.update();
    assert_eq!(toast_text(&mut app), (String::new(), Display::None));
}

/// TK-7: an action row runs its closure and answers its confirmation; a quick key does the same
/// with the panel closed; an A/B row sets arm A then B on one tunable; a press by id (what BRP
/// calls) equals a panel click.
#[test]
fn actions_quick_keys_and_ab_rows_go_through_one_press() {
    let mut app = app();
    assert_eq!(press(app.world_mut(), "boss", None), Ok("boss marked (1)".to_owned()));
    tap(&mut app, &[KeyCode::AltLeft, KeyCode::Digit2]);
    assert_eq!((app.world().resource::<Marks>().0, toast(&app)), (2, "boss marked (2)".to_owned()));
    tap(&mut app, &[KeyCode::AltLeft, KeyCode::Digit1]);
    assert_eq!(tunable(&app, "test.kit.flag"), "on", "Alt+1 flips the flag");
    tap(&mut app, &[KeyCode::Digit1]);
    assert_eq!(tunable(&app, "test.kit.flag"), "on", "a bare digit is not a quick key");

    assert_eq!(press(app.world_mut(), "ab", Some(KitValue::Index(1))), Ok("Flag A/B: new -> stock".to_owned()));
    assert_eq!(tunable(&app, "test.kit.flag"), "off");
    assert_eq!(press(app.world_mut(), "ab", Some(KitValue::Index(0))), Ok("Flag A/B: stock -> new".to_owned()));
    assert_eq!(tunable(&app, "test.kit.flag"), "on");
    assert_eq!(current(app.world(), app.world().resource::<ActiveKit>().kit.row("count").unwrap()), Some(KitValue::Float(2.0)), "a readout reads its action");

    // BRP's value parsing, then the same press as a click on the Look tab's B arm.
    let v = value_from_json(app.world(), "ab", Some(&serde_json::json!(1))).unwrap();
    assert_eq!(v, Some(KitValue::Index(1)));
    press(app.world_mut(), "ab", v).unwrap();
    let by_id = tunable(&app, "test.kit.flag");
    press(app.world_mut(), "ab", Some(KitValue::Index(0))).unwrap();
    open_on(app.world_mut(), "Look");
    app.update();
    let b = find_button(&mut app, &KitButton::Row { row: "ab".into(), value: Some(KitValue::Index(1)) });
    app.world_mut().trigger(Activate { entity: b });
    app.update();
    assert_eq!(tunable(&app, "test.kit.flag"), by_id);
    assert!(press(app.world_mut(), "nope", None).is_err());
}

/// TK-11: answering writes one row with the scene, check and question; the questions are the
/// kit's own; a note is saved on Enter.
#[test]
fn answering_a_check_writes_one_verdict_row() {
    let mut app = app();
    let dir = std::env::temp_dir().join(format!("sf_scenekit_bevy_test_{}", std::process::id()));
    let path = dir.join("scene-verdicts.toml");
    let _ = std::fs::remove_file(&path);
    app.world_mut().resource_mut::<VerdictFile>().path = Some(path.clone());
    open_on(app.world_mut(), "Checks");
    app.update();
    let questions: Vec<String> = app.world_mut().query::<&Text>().iter(app.world()).map(|t| t.0.clone()).filter(|t| t.ends_with('?')).collect();
    assert_eq!(questions, ["Does it react?", "Does it fall?"]);
    let yes = find_button(&mut app, &KitButton::Answer { check: "T-1".into(), question: 0, answer: Answer::Yes });
    app.world_mut().trigger(Activate { entity: yes });
    app.update();
    let file = std::fs::read_to_string(&path).unwrap();
    assert_eq!(file.matches("[[verdict]]").count(), 1);
    assert!(file.contains("scene = \"level-test\"\ncheck = \"T-1\"\nquestion = \"Does it react?\"\nanswer = \"yes\""), "{file}");
    assert_eq!(toast(&app), "T-1 Q1: Yes");

    app.world_mut().resource_mut::<VerdictFile>().notes.insert("T-1".into(), "left side slow".into());
    assert_eq!(save_note(app.world_mut(), "T-1"), "T-1: note saved");
    let file = std::fs::read_to_string(&path).unwrap();
    assert!(file.contains("[[note]]") && file.contains("note = \"left side slow\""), "{file}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A choice whose options come from the scene (`options_from`): the panel lists what the provider gives, a press carries the
/// index into that list, a relabelled list renames the buttons in place (same entities, same index: a click is never
/// misrouted), and a longer list rebuilds the panel.
#[test]
fn a_choice_takes_its_options_from_the_scene() {
    #[derive(Resource)]
    struct Fruit(Vec<String>, usize);
    let kit = r#"Kit(title: "Fruit lab", sections: [( name: "Main", rows: [
      Choice( id: "pick", label: "Fruit", action: "fruit", options_from: "fruits" ),
    ])])"#;
    let mut app = App::new();
    app.add_plugins(MinimalPlugins).init_resource::<ButtonInput<KeyCode>>();
    app.insert_resource(Fruit(vec!["plum".into(), "fig".into(), "quince".into()], 0));
    app.insert_resource(ActiveKit { scene: "level-fruit".into(), kit: Kit::parse(kit).unwrap() });
    app.add_plugins(ScenekitPlugin);
    app.kit_options("fruits", |w| w.resource::<Fruit>().0.clone())
        .kit_value("fruit", |w| Some(KitValue::Index(w.resource::<Fruit>().1)))
        .kit_action("fruit", |w, v| {
            let Some(KitValue::Index(i)) = v else { return "no index".into() };
            w.resource_mut::<Fruit>().1 = i;
            format!("picked {}", w.resource::<Fruit>().0[i])
        });
    app.world_mut().spawn((Window::default(), PrimaryWindow, CursorOptions::default()));
    app.update();
    assert!(app.world().resource::<ActiveKit>().kit.check_options(|o| app.world().resource::<KitActions>().has_options(o)).is_ok());
    set_open(app.world_mut(), true);
    app.update();
    let labels = |app: &mut App| {
        let mut q = app.world_mut().query::<&KitButton>();
        q.iter(app.world()).filter(|b| matches!(b, KitButton::Row { .. })).count()
    };
    assert_eq!(labels(&mut app), 3, "one button per provided option");
    assert_eq!(press(app.world_mut(), "pick", Some(KitValue::Index(2))).unwrap(), "picked quince");
    assert_eq!(app.world().resource::<Fruit>().1, 2);
    let buttons = |app: &mut App| {
        let mut q = app.world_mut().query::<(Entity, &KitButton, &Children)>();
        let found: Vec<(Entity, KitButton, Entity)> = q.iter(app.world()).filter(|(_, b, _)| matches!(b, KitButton::Row { .. })).map(|(e, b, c)| (e, b.clone(), c[0])).collect();
        found.into_iter().map(|(e, b, t)| (e, b, app.world().get::<Text>(t).unwrap().0.clone())).collect::<Vec<_>>()
    };
    let before = buttons(&mut app);
    app.world_mut().resource_mut::<Fruit>().0[1] = "fig (edited)".into();
    app.update();
    app.update();
    let after = buttons(&mut app);
    assert_eq!(after.iter().map(|(e, b, _)| (*e, b.clone())).collect::<Vec<_>>(), before.iter().map(|(e, b, _)| (*e, b.clone())).collect::<Vec<_>>(), "no rebuild: same buttons, same indices");
    let fig = after.iter().find(|(_, b, _)| *b == KitButton::Row { row: "pick".into(), value: Some(KitValue::Index(1)) }).unwrap();
    assert_eq!(fig.2, "fig (edited)", "the button is renamed in place");
    app.world_mut().trigger(Activate { entity: fig.0 });
    app.update();
    assert_eq!(app.world().resource::<Fruit>().1, 1, "a click on the renamed button picks its own option");
    app.world_mut().resource_mut::<Fruit>().0.push("pear".into());
    app.update();
    app.update();
    assert_eq!(labels(&mut app), 4, "a longer list rebuilds the panel");
}

/// A run without the panel (`--screenshot`, benchmarks) can still ask a scene's start to open it.
#[test]
fn opening_the_panel_without_one_does_nothing() {
    let mut world = World::new();
    set_open(&mut world, true);
    assert!(world.get_resource::<KitPanel>().is_none());
}
