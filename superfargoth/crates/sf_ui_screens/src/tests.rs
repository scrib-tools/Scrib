//! Headless screen tests: a Bevy app with UI layout and text but no window or GPU (a camera
//! with a fixed render target), a synthetic gamepad, and the demo data. They check that
//! view-model changes reach the entity tree without rebuilding it, that focus and gamepad
//! navigation follow the view-models, and that an open screen eats game input.

use std::time::Duration;

use bevy::camera::{ComputedCameraValues, RenderTargetInfo};
use bevy::input::InputPlugin;
use bevy::input::gamepad::{Gamepad, GamepadButton};
use bevy::picking::backend::HitData;
use bevy::picking::{InteractionPlugin, PickingPlugin};
use bevy::prelude::*;
use bevy::text::{TextBackgroundColor, TextPlugin, TextSpan};
use bevy::time::TimeUpdateStrategy;
use bevy::ui::UiPlugin;
use bevy::ui::{ComputedNode, UiGlobalTransform};
use bevy_enhanced_input::prelude::*;
use bevy_input_focus::InputFocus;
use bevy_ui_widgets::Activate;
use sf_rpg_ui::{Alphabet, DialogueFocus, DialogueMode, JournalScreen, JournalSeen};
use sf_ui_bevy::{
    ScreenStackRes, SfUiPlugin, UiKeymap, UiRebinder, UiRegistryRes, UiScreenRoot, UiTextPlugin,
};

use crate::demo::{self, DemoInventory, DemoWorld};
use crate::dialogue::{DialogueParts, DialogueTarget};
use crate::hud::HudParts;
use crate::inventory::{InventoryCell, InventoryParts};
use crate::journal::{JournalFragment, JournalPanel, JournalParts};
use crate::keybinds::KeybindsParts;
use crate::*;

const TARGET: UVec2 = UVec2::new(1600, 1000);

struct Ui {
    app: App,
    pad: Entity,
}

impl Ui {
    fn new() -> Self {
        Self::with(|_| {})
    }

    fn with(extra: impl FnOnce(&mut App)) -> Self {
        Self::sized(TARGET, extra)
    }

    /// A screen of `size` physical pixels.
    fn sized(size: UVec2, extra: impl FnOnce(&mut App)) -> Self {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            TransformPlugin,
            AssetPlugin::default(),
            ImagePlugin::default(),
            bevy::image::TextureAtlasPlugin,
            TextPlugin,
            UiPlugin,
            InputPlugin,
            PickingPlugin,
            InteractionPlugin,
            EnhancedInputPlugin,
            SfUiPlugin,
            UiTextPlugin,
        ))
        .add_plugins((SfScreensPlugin, JournalUiPlugin::<DemoWorld>::default()))
        .insert_resource(UiRegistryRes(demo::registry()))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            16,
        )))
        .add_systems(
            Update,
            (
                demo::host_dialogue,
                demo::host_inventory,
                demo::host_container,
            )
                .after(ScreenSystems::Input),
        );
        extra(&mut app);
        app.world_mut().spawn((
            Camera2d,
            Camera {
                computed: ComputedCameraValues {
                    target_info: Some(RenderTargetInfo {
                        physical_size: size,
                        scale_factor: 1.0,
                    }),
                    ..default()
                },
                viewport: Some(bevy::camera::Viewport {
                    physical_size: size,
                    ..default()
                }),
                ..default()
            },
        ));
        app.finish();
        let pad = app.world_mut().spawn(Gamepad::default()).id();
        app.update();
        Self { app, pad }
    }

    fn world(&self) -> &World {
        self.app.world()
    }

    fn world_mut(&mut self) -> &mut World {
        self.app.world_mut()
    }

    /// Spawns a screen root with `bundle` and opens it.
    fn open(&mut self, id: &str, bundle: impl Bundle) -> Entity {
        let root = self
            .world_mut()
            .spawn((UiScreenRoot(id.into()), bundle))
            .id();
        let world = self.world_mut();
        let registry = world.remove_resource::<UiRegistryRes>().unwrap();
        world
            .resource_mut::<ScreenStackRes>()
            .0
            .push(&registry.0, id)
            .unwrap();
        world.insert_resource(registry);
        self.frames(3);
        root
    }

    fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.app.update();
        }
    }

    fn set_button(&mut self, button: GamepadButton, down: bool) {
        let mut pad = self.app.world_mut().get_mut::<Gamepad>(self.pad).unwrap();
        if down {
            pad.digital_mut().press(button);
        } else {
            pad.digital_mut().release(button);
        }
        pad.analog_mut().set(button, if down { 1.0 } else { 0.0 });
    }

    /// Press, a frame, release, two frames (the host and the sync run after the press).
    fn tap(&mut self, button: GamepadButton) {
        self.set_button(button, true);
        self.app.update();
        self.set_button(button, false);
        self.frames(2);
    }

    fn focus(&self) -> Option<Entity> {
        self.world().resource::<InputFocus>().get()
    }

    fn text_of(&self, entity: Entity) -> String {
        let mut out = self
            .world()
            .get::<Text>(entity)
            .map(|t| t.0.clone())
            .unwrap_or_default();
        if let Some(children) = self.world().get::<Children>(entity) {
            for child in children {
                if let Some(span) = self.world().get::<TextSpan>(*child) {
                    out.push_str(&span.0);
                } else {
                    out.push_str(&self.text_of(*child));
                }
            }
        }
        out
    }

    fn class_of(&self, entity: Entity) -> String {
        self.world()
            .get::<sf_ui_css::UiClass>(entity)
            .map(|c| c.0.clone())
            .unwrap_or_default()
    }
}

// ---------------------------------------------------------------- keyed reconciliation

#[derive(Resource, Default)]
struct Keys(Vec<u32>, Option<KeyedChildren<u32>>, Vec<KeyedSync>);

fn sync_keys(mut commands: Commands, mut keys: ResMut<Keys>) {
    let keys = &mut *keys;
    let Some(list) = keys.1.as_mut() else {
        return;
    };
    let report = list.sync(&mut commands, keys.0.clone(), |commands, k| {
        commands.spawn(Name::new(format!("row {k}"))).id()
    });
    keys.2.push(report);
}

#[test]
fn keyed_children_add_remove_and_reorder_without_rebuilding() {
    let mut app = App::new();
    app.init_resource::<Keys>().add_systems(Update, sync_keys);
    let parent = app.world_mut().spawn_empty().id();
    app.world_mut().resource_mut::<Keys>().1 = Some(KeyedChildren::new(parent));
    let children = |app: &App| -> Vec<Entity> {
        app.world()
            .get::<Children>(parent)
            .map(|c| c.to_vec())
            .unwrap_or_default()
    };
    let set = |app: &mut App, keys: &[u32]| {
        app.world_mut().resource_mut::<Keys>().0 = keys.to_vec();
        app.update();
        app.world_mut().resource_mut::<Keys>().2.pop().unwrap()
    };

    let r = set(&mut app, &[1, 2, 3]);
    assert_eq!((r.spawned, r.despawned, r.reordered), (3, 0, false));
    let first = children(&app);
    // Same keys: nothing happens.
    assert!(set(&mut app, &[1, 2, 3]).is_noop());
    // Insert in the middle: one spawn, the order is rewritten, kept rows keep their entity.
    let r = set(&mut app, &[1, 4, 2, 3]);
    assert_eq!((r.spawned, r.despawned, r.reordered), (1, 0, true));
    let now = children(&app);
    assert_eq!(now.len(), 4);
    assert_eq!((now[0], now[2], now[3]), (first[0], first[1], first[2]));
    // Remove from the middle: one despawn, no reorder needed.
    let r = set(&mut app, &[1, 2, 3]);
    assert_eq!((r.spawned, r.despawned, r.reordered), (0, 1, false));
    assert_eq!(children(&app), first);
    // Append at the end: no reorder.
    let r = set(&mut app, &[1, 2, 3, 5]);
    assert_eq!((r.spawned, r.reordered), (1, false));
    // Reverse: only a reorder.
    let r = set(&mut app, &[5, 3, 2, 1]);
    assert_eq!((r.spawned, r.despawned, r.reordered), (0, 0, true));
    let now = children(&app);
    assert_eq!(&now[1..], &[first[2], first[1], first[0]]);
}

// ---------------------------------------------------------------- dialogue

fn open_dialogue(ui: &mut Ui) -> Entity {
    let mut world = demo::world(6, 12);
    let (talk, view) = demo::open_dialogue(&mut world.world);
    ui.world_mut().insert_resource(world);
    ui.world_mut().insert_resource(talk);
    ui.open("dialogue", DialogueScreen::new(view))
}

fn dialogue(ui: &Ui, root: Entity) -> (&DialogueScreen, &DialogueParts) {
    (
        ui.world().get::<DialogueScreen>(root).unwrap(),
        ui.world().get::<DialogueParts>(root).unwrap(),
    )
}

/// A window root's laid-out centre (`UiGlobalTransform` includes its `UiTransform`).
fn centre_of(ui: &Ui, root: Entity) -> (Vec2, Vec2) {
    let at = ui.world().get::<UiGlobalTransform>(root).unwrap();
    let size = ui.world().get::<ComputedNode>(root).unwrap().size();
    (at.translation, size)
}

#[test]
fn the_talk_fills_the_screen_and_the_journal_opens_centred() {
    let mut ui = Ui::new();
    let root = open_dialogue(&mut ui);
    ui.frames(2);
    let (centre, size) = centre_of(&ui, root);
    assert_eq!(size, TARGET.as_vec2());
    // Nothing stands before the person at the left; without records everything is in one frame at the right.
    let parts = dialogue(&ui, root).1;
    let left = |e: Entity| {
        let (at, size) = centre_of(&ui, e);
        at.x - size.x / 2.0
    };
    let row = parts.topics().next().unwrap().1;
    assert!(left(parts.log()).min(left(row)) > TARGET.as_vec2().x * 0.57, "words and answers begin after them");
    // A name stands on one line, not letter under letter.
    let words = ui.world().get::<Children>(row).unwrap()[0];
    let (_, size) = centre_of(&ui, words);
    assert!(size.x > size.y * 3.0, "the words are as wide as the row leaves them: {size}");
    assert!(
        (centre - TARGET.as_vec2() / 2.0).length() < 1.0,
        "dialogue centre {centre}"
    );

    let mut ui = Ui::new();
    let root = open_journal(&mut ui);
    let (centre, size) = centre_of(&ui, root);
    assert!(size.x > 100.0 && size.y > 100.0, "journal size {size}");
    assert!(
        (centre - TARGET.as_vec2() / 2.0).length() < 1.0,
        "journal centre {centre}"
    );
}

#[test]
fn dialogue_syncs_entries_topics_and_choices_by_key() {
    let mut ui = Ui::new();
    let root = open_dialogue(&mut ui);
    let (screen, parts) = dialogue(&ui, root);
    // The greeting, with links on topic names.
    let entries: Vec<_> = parts.entries().collect();
    assert_eq!(entries.len(), 1);
    let greeting = entries[0].1;
    assert!(ui.text_of(greeting).starts_with("Rain again."));
    let link = (0..8)
        .find_map(|run| parts.link(entries[0].0, run))
        .expect("a link span");
    assert!(ui.class_of(link).contains("sf-dialogue-link"));
    // Topics sorted by name, one row each.
    let topics: Vec<String> = parts.topics().map(|(t, _)| t.as_str().to_owned()).collect();
    let mut sorted = topics.clone();
    sorted.sort();
    assert_eq!(topics, sorted);
    assert_eq!(topics.len(), screen.view.topics().len());
    let rows: Vec<Entity> = parts.topics().map(|(_, e)| e).collect();

    // Ask "harbor" with the pointer path (Activate on its row).
    let harbor = parts.topic(&"harbor".into()).unwrap();
    ui.world_mut().trigger(Activate { entity: harbor });
    ui.frames(2);
    let (screen, parts) = dialogue(&ui, root);
    let entries: Vec<_> = parts.entries().collect();
    assert_eq!(entries.len(), 2, "one new line");
    assert_eq!(entries[0].1, greeting, "the old line kept its entity");
    assert!(ui.text_of(entries[1].1).contains("About harbor"));
    assert_eq!(
        parts.topics().map(|(_, e)| e).collect::<Vec<_>>(),
        rows,
        "topic rows kept"
    );
    assert!(!ui.class_of(harbor).contains("new"), "asked: no longer new");
    assert_eq!(screen.view.mode(), DialogueMode::Talking);

    // "ferries" offers choices: numbered buttons; the topic list locks.
    let ferries = parts.topic(&"ferries".into()).unwrap();
    ui.world_mut().trigger(Activate { entity: ferries });
    ui.frames(2);
    let (screen, parts) = dialogue(&ui, root);
    assert_eq!(screen.view.mode(), DialogueMode::Choosing);
    let yes = parts.choice(1).unwrap();
    assert_eq!(ui.text_of(yes), "2. Yes, I will carry it");
    assert!(
        ui.world()
            .get::<bevy_ui::InteractionDisabled>(harbor)
            .is_some()
    );
    assert!(ui.class_of(root).contains("choosing"));
    // Back does nothing while choosing.
    ui.tap(GamepadButton::East);
    assert_eq!(dialogue(&ui, root).0.view.mode(), DialogueMode::Choosing);
    // Confirm on the focused choice (focus mirrors into InputFocus).
    let no = dialogue(&ui, root).1.choice(0).unwrap();
    assert_eq!(ui.focus(), Some(no));
    ui.tap(GamepadButton::DPadDown);
    assert_eq!(ui.focus(), Some(yes));
    ui.tap(GamepadButton::South);
    let (screen, parts) = dialogue(&ui, root);
    assert_eq!(screen.view.mode(), DialogueMode::Talking);
    assert!(parts.choice(0).is_none(), "choices gone");
    let kinds: Vec<String> = parts.entries().map(|(_, e)| ui.class_of(e)).collect();
    assert!(kinds.iter().any(|c| c.contains("chosen")), "{kinds:?}");
    assert!(kinds.iter().any(|c| c.contains("notice")), "{kinds:?}");
}

/// More topics than fit: a mark at the list's edge says so and follows it; with few there is none.
#[test]
fn a_long_list_of_topics_shows_that_there_is_more() {
    for (case, more) in [("dialogue empty", false), ("dialogue persuade", false), ("dialogue", true), ("dialogue fifty", true)] {
        let mut ui = Ui::new();
        let open = [demo::sizes::WINDOWS, demo::sizes::VIEWS, demo::sizes::MENUS, demo::sizes::SMALL, demo::sizes::amounts::AMOUNTS].into_iter().flatten().find(|c| c.name == case).expect("the demo has it").open;
        open(ui.world_mut(), false);
        ui.frames(5);
        let world = ui.world_mut();
        let topics = |class: &sf_ui_css::UiClass| class.0.contains("sf-dialogue-list");
        let list = world.query::<(Entity, &sf_ui_css::UiClass)>().iter(world).find(|(_, c)| topics(c)).expect("the topics").0;
        let mark = world.query_filtered::<(Entity, &ChildOf, &Node), With<scroll_mark::ScrollMark>>().iter(world).find(|(_, l, n)| l.parent() == list && n.display == Display::Flex).map(|m| m.0);
        assert_eq!(mark.is_some(), more, "{case}");
        if let Some(mark) = mark {
            assert_eq!(world.get::<Node>(mark).unwrap().top, Val::Percent(0.0));
            world.get_mut::<ScrollPosition>(list).unwrap().y = 100.0;
            ui.frames(3);
            let Val::Percent(top) = ui.world_mut().get::<Node>(mark).unwrap().top else { panic!("a share of the list") };
            assert!(top > 1.0 && top < 50.0, "{top}");
        }
    }
}

/// Scrolled as far as they go, the topics end at the list's edge and the words at the log's: no empty room below the last one.
#[test]
fn a_talk_does_not_scroll_past_its_last_line() {
    let mut ui = Ui::new();
    let open = demo::sizes::amounts::AMOUNTS.iter().find(|c| c.name == "dialogue fifty").expect("the demo has it").open;
    let root = open(ui.world_mut(), false);
    for i in 0..40 {
        let said = format!("{i}: the river rose in the night, and the ferry at the old crossing has not come back since then, so the traders wait on this side.");
        ui.world_mut().get_mut::<DialogueScreen>(root).unwrap().view.notice(said);
    }
    ui.frames(5);
    let (list, log, topic, entry) = {
        let parts = dialogue(&ui, root).1;
        let topic = parts.topics().last().unwrap().1;
        (ui.world().get::<ChildOf>(ui.world().get::<ChildOf>(topic).unwrap().parent()).unwrap().parent(), parts.log(), topic, parts.entries().last().unwrap().1)
    };
    for (area, last) in [(list, topic), (log, entry)] {
        ui.world_mut().get_mut::<ScrollPosition>(area).unwrap().y = 1.0e6;
        ui.frames(5);
        let end = |e: Entity| ui.world().get::<UiGlobalTransform>(e).unwrap().translation.y + ui.world().get::<ComputedNode>(e).unwrap().size().y / 2.0;
        assert!((end(area) - end(last)).abs() < 2.0, "the list ends at {}, its last line at {}", end(area), end(last));
    }
}

/// Every list of a screen has the mark without asking for it, keeps one after its rows were made anew, and does not scroll past its last row.
#[test]
fn a_long_list_has_one_mark_and_ends_at_its_last_row() {
    let mut ui = Ui::new();
    let root = ui.open("journal", Name::new("a made-up screen"));
    let list = {
        let colors = ui.world().resource::<ScreenColors>().clone();
        let mut commands = ui.world_mut().commands();
        let frame = kit::full_screen(&mut commands, root, "sf-made-up", "Fifty", &colors);
        kit::list(&mut commands, frame.body, "sf-made-up-list", 1.0)
    };
    ui.world_mut().flush();
    let fill = |ui: &mut Ui, rows: usize| {
        let colors = ui.world().resource::<ScreenColors>().clone();
        let mut commands = ui.world_mut().commands();
        commands.entity(list).despawn_children();
        let rows: Vec<Entity> = (0..rows).map(|i| kit::row(&mut commands, list, "sf-made-up-row", format!("Row {i}"), "", &colors).button).collect();
        ui.world_mut().flush();
        ui.frames(5);
        rows
    };
    let marks = |ui: &mut Ui| {
        let world = ui.world_mut();
        world.query_filtered::<(Option<&ChildOf>, &Node), With<scroll_mark::ScrollMark>>().iter(world).filter(|(_, n)| n.display == Display::Flex).map(|(l, _)| l.map(ChildOf::parent)).collect::<Vec<_>>()
    };
    fill(&mut ui, 3);
    assert!(marks(&mut ui).is_empty(), "all of it is there");
    for _ in 0..2 {
        let rows = fill(&mut ui, 50);
        assert_eq!(marks(&mut ui), [Some(list)]);
        // Put in another order, as `KeyedChildren` does.
        let turned: Vec<Entity> = rows.iter().rev().copied().collect();
        ui.world_mut().entity_mut(list).replace_children(&turned);
        ui.frames(5);
        assert_eq!(marks(&mut ui), [Some(list)]);
        ui.world_mut().entity_mut(list).insert(ScrollPosition(Vec2::new(0.0, 1.0e6)));
        ui.frames(5);
        let bottom = |e: Entity| {
            let e = ui.world().entity(e);
            e.get::<UiGlobalTransform>().unwrap().translation.y + e.get::<ComputedNode>().unwrap().size().y / 2.0
        };
        assert!((bottom(rows[0]) - bottom(list)).abs() < 2.0, "{} {}", bottom(rows[0]), bottom(list));
    }
    fill(&mut ui, 3);
    assert!(marks(&mut ui).is_empty(), "it fits again");
}

/// What the host tells beside the talk is a line of the log, in its words and the notice look.
#[test]
fn dialogue_draws_a_hosts_notice() {
    let mut ui = Ui::new();
    let root = open_dialogue(&mut ui);
    ui.world_mut().get_mut::<DialogueScreen>(root).unwrap().view.notice("Two lamps for you.");
    ui.frames(2);
    let entries: Vec<_> = dialogue(&ui, root).1.entries().collect();
    assert_eq!(entries.len(), 2, "after the greeting");
    assert_eq!(ui.text_of(entries[1].1), "Two lamps for you.");
    assert!(ui.class_of(entries[1].1).contains("notice"));
}

#[test]
fn dialogue_gamepad_focus_and_link_cursor() {
    let mut ui = Ui::new();
    let root = open_dialogue(&mut ui);
    let first_row = dialogue(&ui, root).1.topics().next().unwrap().1;
    assert_eq!(
        ui.focus(),
        Some(first_row),
        "focus starts on the topic list"
    );
    ui.tap(GamepadButton::DPadDown);
    let second_row = dialogue(&ui, root).1.topics().nth(1).unwrap().1;
    assert_eq!(ui.focus(), Some(second_row));

    // Left: into the text, the link cursor lights a span; InputFocus is cleared.
    ui.tap(GamepadButton::DPadLeft);
    let (screen, parts) = dialogue(&ui, root);
    let Some(DialogueFocus::Link { entry, run }) = screen.view.focus().cloned() else {
        panic!("link focus expected, got {:?}", screen.view.focus());
    };
    let span = parts.link(entry, run).unwrap();
    assert!(ui.world().get::<TextBackgroundColor>(span).is_some());
    assert_eq!(ui.focus(), None);
    // Confirm follows the link: a new line, the cursor's background moves on.
    let before = parts.entries().count();
    ui.tap(GamepadButton::South);
    let parts = dialogue(&ui, root).1;
    assert_eq!(parts.entries().count(), before + 1);
    // Right: back to the remembered row.
    ui.tap(GamepadButton::DPadRight);
    assert!(matches!(
        dialogue(&ui, root).0.view.focus(),
        Some(DialogueFocus::Topic(_))
    ));
    assert!(ui.focus().is_some());
    // "wells" forces goodbye; Back says goodbye and the screen closes.
    let wells = dialogue(&ui, root).1.topic(&"wells".into()).unwrap();
    ui.world_mut().trigger(Activate { entity: wells });
    ui.frames(2);
    assert_eq!(dialogue(&ui, root).0.view.mode(), DialogueMode::GoodbyeOnly);
    ui.tap(GamepadButton::East);
    assert!(
        ui.world()
            .resource::<ScreenStackRes>()
            .0
            .input_target()
            .is_none(),
        "closed"
    );
}

/// A synthetic mouse pointer event on `entity`, as the picking backend sends it.
fn pointer_hit(ui: &mut Ui) -> (Pointer, HitData) {
    let camera = ui
        .world_mut()
        .query_filtered::<Entity, With<Camera>>()
        .single(ui.world())
        .unwrap();
    let pointer = Pointer::new(
        bevy::picking::pointer::PointerId::Mouse,
        bevy::picking::pointer::Location {
            target: bevy::camera::NormalizedRenderTarget::None {
                width: TARGET.x,
                height: TARGET.y,
            },
            position: Vec2::ZERO,
        },
    );
    (pointer, HitData::new(camera, 0.0, None, None))
}

fn hover(ui: &mut Ui, entity: Entity) {
    let (pointer, hit) = pointer_hit(ui);
    ui.world_mut()
        .trigger(PointerOver {
            entity,
            pointer,
            hit,
        });
    ui.frames(2);
}

fn unhover(ui: &mut Ui, entity: Entity) {
    let (pointer, hit) = pointer_hit(ui);
    ui.world_mut()
        .trigger(PointerOut {
            entity,
            pointer,
            hit,
        });
    ui.frames(2);
}

fn first_link(ui: &Ui, root: Entity) -> Entity {
    let parts = dialogue(ui, root).1;
    let (entry, _) = parts.entries().next().unwrap();
    (0..8)
        .find_map(|run| parts.link(entry, run))
        .expect("a link span")
}

/// BG-47: hovering a link lights it; the pointer leaving it puts the light out (the focus
/// goes back to the topic list), as `OpenMW`'s `color_link_over` only lasts the hover.
#[test]
fn dialogue_link_hover_ends_when_the_pointer_leaves() {
    let mut ui = Ui::new();
    let root = open_dialogue(&mut ui);
    let link = first_link(&ui, root);
    hover(&mut ui, link);
    assert!(
        ui.world().get::<TextBackgroundColor>(link).is_some(),
        "hovered link lit"
    );
    unhover(&mut ui, link);
    assert!(
        ui.world().get::<TextBackgroundColor>(link).is_none(),
        "still lit after the pointer left"
    );
    assert!(
        matches!(
            dialogue(&ui, root).0.view.focus(),
            Some(DialogueFocus::Topic(_))
        ),
        "focus back on the list: {:?}",
        dialogue(&ui, root).0.view.focus()
    );
    assert!(ui.focus().is_some(), "a topic row holds InputFocus again");

    // Leaving a link that isn't lit (the gamepad cursor sits elsewhere) changes nothing.
    ui.tap(GamepadButton::DPadDown);
    let before = dialogue(&ui, root).0.view.focus().cloned();
    unhover(&mut ui, link);
    assert_eq!(dialogue(&ui, root).0.view.focus().cloned(), before);
}

/// BG-48: a topic name the speaker has nothing on is plain text, as in `OpenMW` (its keyword
/// search holds only the speaker's topics, `apps/openmw/mwgui/dialogue.cpp:634` @ 4e718b5):
/// no link colour, nothing to click or hover.
#[test]
fn dialogue_unavailable_topic_names_are_plain_text() {
    let mut ui = Ui::new();
    let root = open_dialogue(&mut ui);
    let harbor_links = |ui: &Ui| {
        let (screen, parts) = dialogue(ui, root);
        let entry = screen.view.entries().next().unwrap();
        let sf_rpg_ui::EntryKind::Line(line) = &entry.kind else {
            panic!("greeting line");
        };
        line.runs
            .iter()
            .enumerate()
            .filter(|(_, r)| r.link.as_ref().is_some_and(|l| l.topic.as_str() == "harbor"))
            .map(|(i, _)| (i, parts.link(entry.id, i)))
            .collect::<Vec<_>>()
    };
    let before = harbor_links(&ui);
    assert!(
        before.iter().all(|(_, span)| span.is_some()),
        "harbor is a link while the speaker knows it"
    );
    // The speaker loses "harbor": its name in the greeting turns plain.
    {
        let world = ui.world_mut();
        let talk = world.remove_resource::<demo::DemoTalk>().unwrap();
        let known = world.resource::<DemoWorld>().world.topics.clone();
        let available: Vec<_> = talk
            .session
            .available_topics(&talk.db, &demo::DemoRules, &known)
            .into_iter()
            .filter(|t| t.as_str() != "harbor")
            .collect();
        let mut screen = world.get_mut::<DialogueScreen>(root).unwrap();
        screen
            .view
            .refresh(&talk.db, talk.session.state(), &available, &known);
        world.insert_resource(talk);
    }
    ui.frames(2);
    let after = harbor_links(&ui);
    assert_eq!(after.len(), before.len(), "the run is kept in the view");
    for (_, span) in &after {
        assert!(span.is_none(), "an unavailable name has no link span");
    }
    let (_, node) = dialogue(&ui, root).1.entries().next().unwrap();
    let text = ui.world().get::<Children>(node).unwrap()[0];
    for span in ui.world().get::<Children>(text).unwrap() {
        if ui.world().get::<TextSpan>(*span).map(|s| s.0.as_str()) == Some("harbor") {
            assert!(!ui.class_of(*span).contains("sf-dialogue-link"));
            assert!(ui.world().get::<DialogueTarget>(*span).is_none());
        }
    }
}

// ---------------------------------------------------------------- input routing

#[derive(Component)]
struct Gameplay;

#[derive(InputAction)]
#[action_output(bool)]
struct Jump;

#[derive(Resource, Default)]
struct Jumps(u32);

fn count_jumps(_: On<Start<Jump>>, mut jumps: ResMut<Jumps>) {
    jumps.0 += 1;
}

#[test]
fn an_open_screen_eats_game_input() {
    let mut ui = Ui::with(|app| {
        app.add_input_context::<Gameplay>()
            .init_resource::<Jumps>()
            .add_observer(count_jumps);
    });
    let context = ui.world_mut().spawn(Gameplay).id();
    let jump = ui
        .world_mut()
        .spawn((ActionOf::<Gameplay>::new(context), Action::<Jump>::new()))
        .id();
    ui.world_mut()
        .spawn((Binding::from(GamepadButton::South), BindingOf(jump)));
    ui.world_mut().insert_resource(demo::hud());
    ui.open("hud", HudScreen);
    ui.tap(GamepadButton::South);
    assert_eq!(
        ui.world().resource::<Jumps>().0,
        1,
        "the HUD lets A through"
    );
    let root = open_dialogue(&mut ui);
    ui.tap(GamepadButton::DPadDown);
    let before = dialogue(&ui, root).1.entries().count();
    ui.tap(GamepadButton::South);
    assert_eq!(
        ui.world().resource::<Jumps>().0,
        1,
        "A went to the dialogue"
    );
    assert_eq!(dialogue(&ui, root).1.entries().count(), before + 1);
    // Closed again: gameplay gets A back.
    ui.world_mut()
        .resource_mut::<ScreenStackRes>()
        .0
        .close("dialogue");
    ui.frames(2);
    ui.tap(GamepadButton::South);
    assert_eq!(ui.world().resource::<Jumps>().0, 2);
}

// ---------------------------------------------------------------- inventory

fn open_inventory(ui: &mut Ui, stacks: usize) -> Entity {
    let inventory = DemoInventory::new(stacks);
    let view = inventory.view();
    ui.world_mut().insert_resource(inventory);
    let root = ui.open("inventory", InventoryScreen::new(view));
    ui.frames(3);
    root
}

/// Icons are drawn as soon as the window opens, on every cell, without a hover (owner
/// 2026-11-29: "icons only appearing on hover"; IV-1). The cells spawn in the same frame as
/// their first bind, and the first frame's row places are their real ones.
#[test]
fn inventory_icons_show_without_hover() {
    let mut ui = Ui::new();
    let mut demo = DemoInventory::new(12);
    demo.catalog.icons = true;
    {
        let mut images = ui.world_mut().resource_mut::<sf_ui_bevy::RichImages>();
        for category in ["weapon", "armor", "food", "misc"] {
            images.insert(format!("demo/{category}.png"), Handle::default());
        }
    }
    let view = demo.view();
    ui.world_mut().insert_resource(demo);
    let root = ui.open("inventory", InventoryScreen::new(view));
    ui.frames(1);
    let parts = inventory(&ui, root).1;
    let bound: Vec<(Entity, Entity)> = parts
        .grid_pane()
        .cell_icons()
        .filter(|(cell, _)| {
            ui.world()
                .get::<InventoryCell>(*cell)
                .is_some_and(|c| c.0.is_some())
        })
        .collect();
    assert!(bound.len() >= 12, "every stack has a cell: {}", bound.len());
    for (cell, icon) in &bound {
        let node = ui.world().get::<Node>(*icon).unwrap();
        assert_ne!(node.display, Display::None, "cell {cell} icon hidden before any hover");
        assert!(ui.world().get::<ImageNode>(*icon).is_some());
    }
    // Rows sit at their own places from the first frame (no pile-up at the top).
    let mut tops: Vec<Val> = parts
        .grid_pane()
        .row_entities()
        .map(|row| ui.world().get::<Node>(row).unwrap().top)
        .collect();
    tops.dedup();
    assert!(tops.len() > 1, "rows all at one place: {tops:?}");
}

/// The records of the demo's Carry view (one more category, tab or sort is one more row).
const CARRY_RECORDS: &str = r#"[
  define(kind: "inv.tab", id: "all", value: (label: "All", icon: "demo/all.png")),
  define(kind: "inv.tab", id: "gear", value: (label: "Gear", icon: "demo/gear.png", order: 1, shows: Categories(["weapon", "armor"]))),
  define(kind: "inv.tab", id: "odds", value: (label: "Odds", order: 2, shows: Categories(["misc"]))),
  define(kind: "inv.category", id: "weapon", value: (verbs: [(verb: Equip, label: "Equip")], headline: Some("damage"))),
  define(kind: "inv.category", id: "armor", value: (rank: 1, verbs: [(verb: Equip, label: "Wear")], headline: Some("armor"))),
  define(kind: "inv.category", id: "food", value: (rank: 2, verbs: [(verb: Use, label: "Eat")], more: [(verb: Drop, label: "Put down")])),
  define(kind: "inv.stat", id: "armor", value: (label: "Armour", order: 1, facts: Always)),
  define(kind: "inv.stat", id: "damage", value: (label: "Damage", order: 0, facts: Below(9))),
  define(kind: "inv.sort", id: "bag", value: (label: "Bag", keys: [])),
  define(kind: "inv.sort", id: "value", value: (label: "Value", order: 1, keys: [(field: "value", descending: true)])),
]"#;

fn carry_data() -> sf_ui_inventory::InventoryData {
    let mut db = sf_records::RecordDb::new();
    sf_ui_inventory::register_kinds(&mut db).unwrap();
    let source = db.add_source("demo", &[]);
    let outcome =
        sf_records::apply_record_file(&mut db, source, CARRY_RECORDS, sf_records::RecordFormat::Ron).unwrap();
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    sf_ui_inventory::InventoryData::from_db(&db)
}

fn open_carry(ui: &mut Ui, stacks: usize) -> Entity {
    let mut demo = DemoInventory::new(stacks);
    demo.catalog.icons = true;
    {
        let mut images = ui.world_mut().resource_mut::<sf_ui_bevy::RichImages>();
        for name in ["weapon", "armor", "food", "misc", "all", "gear"] {
            images.insert(format!("demo/{name}.png"), Handle::default());
        }
    }
    let data = carry_data();
    let mut view = demo.view();
    view.set_tabs(data.tabs.clone());
    let mut screen = InventoryScreen::new(view).with_layout(InventoryLayout::Carry).with_data(data, 0);
    screen.money = 1234;
    ui.world_mut().insert_resource(demo);
    let root = ui.open("inventory", screen);
    ui.frames(4);
    root
}

fn carry(ui: &Ui, root: Entity) -> CarryView {
    inventory(ui, root).1.carry().expect("the Carry view")
}

/// Every descendant of `root` whose class list has `class`.
fn with_class(ui: &Ui, root: Entity, class: &str) -> Vec<Entity> {
    let mut out = Vec::new();
    let mut open = vec![root];
    while let Some(e) = open.pop() {
        if ui.class_of(e).split_whitespace().any(|c| c == class) {
            out.push(e);
        }
        open.extend(ui.world().get::<Children>(e).into_iter().flatten().copied());
    }
    out
}

fn shown(ui: &Ui, entity: Entity) -> bool {
    ui.world().get::<Node>(entity).unwrap().display != Display::None
}

/// The words of the line of keys in the Carry and the Wear view, in order.
fn carry_verbs(ui: &Ui, root: Entity) -> Vec<String> {
    let (labels, own) = (ui.world().resource::<ScreenLabels>(), ui.world().resource::<LegendLabels>());
    let list = ui.world().get::<InventoryScreen>(root).unwrap().legend(labels, own, None);
    list.into_iter().map(|(_, word)| word).collect()
}

/// A laid-out node's box: its top-left and bottom-right corners.
fn rect_of(ui: &Ui, entity: Entity) -> (Vec2, Vec2) {
    let node = ui.world().get::<ComputedNode>(entity).unwrap();
    let at = ui.world().get::<UiGlobalTransform>(entity).unwrap().translation;
    (at - node.size() / 2.0, at + node.size() / 2.0)
}

/// BG-283: a cell is an icon, a count of more than one and one marker, none of them over another; no cell has a name.
#[test]
fn carry_cells_show_icon_count_and_one_marker_without_overlap() {
    let mut ui = Ui::new();
    let root = open_carry(&mut ui, 12);
    assert_eq!(rect_of(&ui, root), (Vec2::ZERO, TARGET.as_vec2()), "the whole screen");
    assert!(with_class(&ui, root, "sf-inventory-name").is_empty(), "no names in the grid");
    let (screen, parts) = inventory(&ui, root);
    let bound: Vec<(Entity, sf_rpg::StackId)> =
        parts.cells().filter_map(|c| Some((c, ui.world().get::<InventoryCell>(c)?.0?))).collect();
    assert_eq!(bound.len(), 12);
    for (cell, stack) in bound {
        let row = screen.view.row(stack).unwrap();
        let part = |class: &str| with_class(&ui, cell, class)[0];
        let (icon, count, marker) = (part("sf-carry-icon"), part("sf-carry-count"), part("sf-carry-marker"));
        assert!(shown(&ui, icon), "{} has its icon", row.info.name);
        let expected = if row.stack.count > 1 { row.stack.count.to_string() } else { String::new() };
        assert_eq!(ui.text_of(count), expected, "{}", row.info.name);
        assert_eq!(shown(&ui, marker), row.is_equipped(), "{}: worn", row.info.name);
        let ((icon_min, icon_max), (_, marker_max)) = (rect_of(&ui, icon), rect_of(&ui, marker));
        assert!(!shown(&ui, marker) || marker_max.x <= icon_min.x || marker_max.y <= icon_min.y, "marker over icon");
        let (cell_min, cell_max) = rect_of(&ui, cell);
        assert!((cell_max - cell_min - Vec2::splat(78.0)).length() < 0.5, "84 px at 1080 is 78 at 1000");
        assert!(icon_min.cmpge(cell_min).all() && icon_max.cmple(cell_max).all(), "icon inside its cell");
    }
}

/// A thousand items: the pool holds the window only, the cells keep their size, the frame is on the focused one.
#[test]
fn carry_grid_stays_virtual_with_a_thousand_items() {
    let mut ui = Ui::new();
    let root = open_carry(&mut ui, 1000);
    let (screen, parts) = inventory(&ui, root);
    assert_eq!(screen.view.rows().len(), 1000);
    let (pool, cells) = (parts.pool_len(), parts.cells().count());
    assert!(cells < 250, "{cells} cells for 1000 stacks");
    ui.set_button(GamepadButton::DPadDown, true);
    ui.frames(90);
    ui.set_button(GamepadButton::DPadDown, false);
    ui.frames(3);
    let (screen, parts) = inventory(&ui, root);
    assert!(screen.grid.scroll() > 0.0);
    assert!(parts.pool_len() <= pool + 2, "pool {} > {pool} + 2", parts.pool_len());
    let cell = parts.cell_of(screen.view.focus().unwrap()).expect("focused cell in the window");
    let frames = with_class(&ui, root, "sf-carry-focus");
    assert_eq!(frames.len(), 1, "one focus frame");
    assert!(shown(&ui, frames[0]));
    let ((a, b), (c, d)) = (rect_of(&ui, cell), rect_of(&ui, frames[0]));
    assert!((a - c).length() < 1.5 && (b - d).length() < 1.5, "frame {c}..{d} on cell {a}..{b}");
}

/// The focused item beside the grid: its name, one number with the difference to the worn one, the verbs its category
/// offers; nothing is offered for an item whose category has none.
#[test]
fn carry_detail_and_footer_follow_the_focused_item() {
    let mut ui = Ui::new();
    let root = open_carry(&mut ui, 12);
    let view = carry(&ui, root);
    // blade_0 is worn: its number, no difference, and it can be taken off.
    assert_eq!(ui.text_of(view.name), "blade 0");
    assert_eq!(ui.text_of(view.number), "6");
    assert_eq!(ui.text_of(view.delta), "");
    assert!(!shown(&ui, view.arrow) && shown(&ui, view.picture));
    assert_eq!(carry_verbs(&ui, root), ["Take off", "Sort", "Back"]);
    assert!(ui.text_of(with_class(&ui, root, "sf-carry-money")[0]).ends_with("1234"));
    // bread: eaten, no number.
    ui.tap(GamepadButton::DPadRight);
    ui.tap(GamepadButton::DPadRight);
    assert_eq!(carry_verbs(&ui, root), ["Eat", "Put down", "Sort", "Back"]);
    assert_eq!(ui.text_of(view.number), "");
    // A trinket has no record: nothing to do with it, and A does nothing.
    ui.tap(GamepadButton::DPadRight);
    assert_eq!(carry_verbs(&ui, root), ["Sort", "Back"]);
    // blade_4: 10 against the worn 6.
    ui.tap(GamepadButton::DPadRight);
    ui.frames(2);
    assert_eq!(ui.text_of(view.name), "blade 4");
    assert_eq!((ui.text_of(view.number), ui.text_of(view.delta)), ("10".into(), "+4".into()));
    assert!(shown(&ui, view.arrow));
    assert!(ui.class_of(view.delta).contains("better") && !ui.class_of(view.arrow).contains("down"));
}

/// The top row: an icon per tab (the word where there is none), the selected tab's word, and the sort control.
#[test]
fn carry_tabs_are_icons_and_the_sort_control_cycles() {
    let mut ui = Ui::new();
    let root = open_carry(&mut ui, 12);
    let view = carry(&ui, root);
    let tab = |ui: &Ui, i| inventory(ui, root).1.tab(i).unwrap();
    assert_eq!(ui.text_of(tab(&ui, 0)), "", "an icon, no word");
    assert_eq!(with_class(&ui, tab(&ui, 1), "sf-carry-tab-icon").len(), 1);
    assert_eq!(ui.text_of(tab(&ui, 2)), "Odds", "no icon: the word");
    assert_eq!(ui.text_of(view.tab_name), "All");
    ui.tap(GamepadButton::RightTrigger);
    assert_eq!(ui.text_of(view.tab_name), "Gear");
    assert!(ui.class_of(tab(&ui, 1)).contains("selected"));
    ui.tap(GamepadButton::LeftTrigger);

    assert_eq!(ui.text_of(view.sort), "Bag");
    ui.tap(GamepadButton::RightThumb);
    assert_eq!(ui.text_of(view.sort), "Value");
    let order = visible(&mut ui, root);
    let values: Vec<i64> = order.iter().map(|s| inventory(&ui, root).0.view.row(*s).unwrap().info.value).collect();
    assert!(values.windows(2).all(|w| w[0] >= w[1]), "{values:?}");
    ui.world_mut().trigger(Activate { entity: view.sort });
    ui.frames(2);
    assert_eq!(ui.text_of(view.sort), "Bag", "a click does the same, and it wraps");
}

/// Owner 2026-12-16 ("clicking makes the cursor go down"): the mouse never scrolls the grid. After the arrows went down
/// the list, hovering and using up items under the pointer leaves the list where it is and the focus where it was.
#[test]
fn carry_hover_and_use_never_move_the_list() {
    let mut ui = Ui::new();
    let root = open_carry(&mut ui, 1000);
    for _ in 0..24 {
        ui.tap(GamepadButton::DPadDown);
    }
    // The wheel goes back up by a row and a half: the last visible row is cut.
    {
        let mut screen = ui.world_mut().get_mut::<InventoryScreen>(root).unwrap();
        let row = screen.grid.cell_extent();
        screen.grid.scroll_by(-5.5 * row);
    }
    ui.frames(2);
    let scroll = |ui: &Ui| inventory(ui, root).0.grid.scroll();
    let at = scroll(&ui);
    assert!(at > 0.0);
    let order = visible(&mut ui, root);
    let columns = inventory(&ui, root).0.grid.columns();
    let (extent, viewport) = {
        let grid = &inventory(&ui, root).0.grid;
        (grid.cell_extent(), grid.viewport())
    };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a small row number
    let last_row = ((at + viewport) / extent).floor() as usize;
    for index in [(last_row - 2) * columns + 1, last_row * columns + 2] {
        let cell = inventory(&ui, root).1.cell_of(order[index]).expect("in the window");
        hover(&mut ui, cell);
        assert!((scroll(&ui) - at).abs() < 0.01, "hover scrolled to {} from {at}", scroll(&ui));
    }
    // Uses up the hovered stack, three times at the same place.
    let index = last_row * columns + 2;
    for _ in 0..3 {
        let stack = inventory(&ui, root).0.view.focus().unwrap();
        assert_eq!(visible(&mut ui, root)[index], stack);
        ui.world_mut().resource_scope(|world, mut demo: Mut<DemoInventory>| {
            let count = demo.loadout.inventory().get(stack).unwrap().count;
            demo.loadout.take(stack, count).unwrap();
            let mut screen = world.get_mut::<InventoryScreen>(root).unwrap();
            screen.view.sync(&demo.loadout, &demo.equip.table, &demo.catalog);
        });
        ui.frames(2);
        let now = inventory(&ui, root).0.view.focus().unwrap();
        assert_eq!(visible(&mut ui, root)[index], now, "the next item takes the place of the used one");
        assert!((scroll(&ui) - at).abs() < 0.01, "use scrolled to {} from {at}", scroll(&ui));
    }
}

/// The scrollbar: wide under the pointer; a drag and a press on its strip go anywhere in the list at once.
#[test]
fn carry_scrollbar_widens_drags_and_jumps() {
    carry_scrollbar(1.0);
}

#[test]
fn carry_scrollbar_drags_and_jumps_at_another_interface_size() {
    carry_scrollbar(1.5);
}

fn carry_scrollbar(interface: f32) {
    use bevy::picking::events::PointerPress;
    use bevy::picking::pointer::PointerButton;
    let mut ui = Ui::new();
    ui.world_mut().resource_mut::<UiSettings>().interface_scale = interface;
    let root = open_carry(&mut ui, 1000);
    assert_eq!(ui.world().resource::<UiScale>().0.to_bits(), interface.to_bits());
    let track = with_class(&ui, root, "sf-carry-scroll")[0];
    let thumb = with_class(&ui, root, "sf-carry-scroll-thumb")[0];
    let width = |ui: &Ui| rect_of(ui, thumb).1.x - rect_of(ui, thumb).0.x;
    let middle = |ui: &Ui| rect_of(ui, thumb).1.x.midpoint(rect_of(ui, thumb).0.x);
    let (thin, centre) = (width(&ui), middle(&ui));
    hover(&mut ui, track);
    ui.frames(20);
    assert!(width(&ui) > thin * 1.5, "{} from {thin}", width(&ui));
    assert!((middle(&ui) - centre).abs() <= 1.0, "it grows to both sides: {} from {centre}", middle(&ui));
    let (top, bottom) = rect_of(&ui, track);
    let at = |y: f32| Vec2::new(top.x + 2.0, top.y + (bottom.y - top.y) * y);
    let grid = |ui: &Ui| inventory(ui, root).0.grid.thumb().unwrap();
    let length = grid(&ui).1;
    // Pressed in the middle: the bar's middle goes there. Dragged to the end and past it: the end.
    let (mut pointer, hit) = pointer_hit(&mut ui);
    pointer.position = at(0.5);
    let press = PointerPress { entity: track, pointer: pointer.clone(), hit, button: PointerButton::Primary, count: 1 };
    ui.world_mut().trigger(press);
    ui.frames(2);
    assert!((grid(&ui).0 + length / 2.0 - 0.5).abs() < 0.01, "{:?}", grid(&ui));
    for (y, want) in [(0.25, 0.25 - length / 2.0), (1.4, 1.0 - length), (-0.3, 0.0)] {
        pointer.position = at(y);
        ui.world_mut().trigger(PointerDrag {
            entity: track,
            pointer: pointer.clone(),
            button: PointerButton::Primary,
            distance: Vec2::ZERO,
            delta: Vec2::ZERO,
        });
        ui.frames(2);
        assert!((grid(&ui).0 - want).abs() < 0.01, "dragged to {y}: {:?}, not {want}", grid(&ui));
    }
    unhover(&mut ui, track);
    assert!(width(&ui) > thin * 1.5, "still held");
}

/// The scrollbar glides between thin and wide in `scroll_glide` seconds, to both sides; the time is a tunable; reduced motion
/// jumps; and the strip takes a press in the middle of the glide.
#[test]
fn carry_scrollbar_glides_between_thin_and_wide() {
    use crate::inventory::InventoryGridStyle;
    let widths = |glide: f32, reduce: bool, frames: usize| {
        let mut ui = Ui::new();
        ui.world_mut().resource_mut::<InventoryGridStyle>().scroll_glide = glide;
        if reduce {
            ui.world_mut().resource_mut::<sf_ui_bevy::motion::UiFeel>().style.reduce = true;
        }
        let root = open_carry(&mut ui, 1000);
        let track = with_class(&ui, root, "sf-carry-scroll")[0];
        let thumb = with_class(&ui, root, "sf-carry-scroll-thumb")[0];
        let width = |ui: &Ui| rect_of(ui, thumb).1.x - rect_of(ui, thumb).0.x;
        let thin = width(&ui);
        hover(&mut ui, track);
        ui.frames(frames);
        let during = width(&ui);
        ui.frames(8);
        (thin, during, width(&ui))
    };
    // 16 ms a frame, two of them inside `hover`: at 0.2 s the bar is part of the way.
    let (thin, midway, wide) = widths(0.2, false, 3);
    assert!(wide > thin * 1.5, "{wide} from {thin}");
    assert!(midway > thin && midway < wide - 0.5, "in between: {thin} < {midway} < {wide}");
    let (_, slower, _) = widths(0.4, false, 3);
    assert!(slower < midway, "a longer time is further behind: {slower} vs {midway}");
    let (thin, jumped, wide) = widths(0.0, false, 0);
    assert!((jumped - wide).abs() < 0.01 && wide > thin * 1.5, "0 s jumps: {jumped} of {wide}");
    let (_, reduced, wide) = widths(0.4, true, 0);
    assert!((reduced - wide).abs() < 0.01, "reduced motion jumps: {reduced} of {wide}");
}

/// The wheel: the list eases to its new place and stops there; a key press ends the glide.
#[test]
fn carry_wheel_glides_and_settles() {
    let mut ui = Ui::new();
    let root = open_carry(&mut ui, 1000);
    let row = inventory(&ui, root).0.grid.cell_extent();
    let scroll = |ui: &Ui| inventory(ui, root).0.grid.scroll();
    let notch = |ui: &mut Ui| {
        ui.world_mut().write_message(bevy::input::mouse::MouseWheel {
            unit: bevy::input::mouse::MouseScrollUnit::Line,
            x: 0.0,
            y: -1.0,
            window: Entity::PLACEHOLDER,
            phase: bevy::input::touch::TouchPhase::Moved,
        });
    };
    notch(&mut ui);
    ui.frames(1);
    let first = scroll(&ui);
    assert!(first > 0.0 && first < row, "answers in the same frame, not there yet: {first} of {row}");
    notch(&mut ui);
    ui.frames(60);
    assert!((scroll(&ui) - 2.0 * row).abs() < 0.01, "two notches, two rows: {} of {row}", scroll(&ui));
}

/// Owner 2026-12-16 ("C doesn't sort but pushes the slider down"): a new order starts at its first item, at the top; so
/// does a category that doesn't hold the focused item.
#[test]
fn carry_a_new_order_or_category_starts_at_the_top() {
    let mut ui = Ui::new();
    let root = open_carry(&mut ui, 1000);
    for _ in 0..12 {
        ui.tap(GamepadButton::DPadDown);
    }
    assert!(inventory(&ui, root).0.grid.scroll() > 0.0);
    ui.tap(GamepadButton::RightThumb);
    let first = visible(&mut ui, root)[0];
    let screen = inventory(&ui, root).0;
    assert_eq!((screen.view.focus(), screen.grid.scroll()), (Some(first), 0.0));

    for _ in 0..12 {
        ui.tap(GamepadButton::DPadDown);
    }
    // A blade or a helm is in Gear; step off to bread, which is not.
    let order = visible(&mut ui, root);
    let screen = inventory(&ui, root).0;
    let at = order.iter().position(|s| Some(*s) == screen.view.focus()).unwrap();
    let bread = order[at..].iter().copied().find(|s| screen.view.row(*s).unwrap().info.category.as_str() == "food").unwrap();
    ui.world_mut().get_mut::<InventoryScreen>(root).unwrap().view.set_focus(Some(bread));
    ui.frames(2);
    ui.tap(GamepadButton::RightTrigger);
    let first = visible(&mut ui, root)[0];
    let screen = inventory(&ui, root).0;
    assert_eq!((screen.view.focus(), screen.grid.scroll()), (Some(first), 0.0));
}

/// Looking at a new item clears its marker; an empty tab says so.
#[test]
fn carry_new_marker_clears_on_focus_and_an_empty_bag_says_so() {
    let mut ui = Ui::new();
    let root = open_carry(&mut ui, 12);
    let second = visible(&mut ui, root)[1];
    let item = inventory(&ui, root).0.view.row(second).unwrap().stack.item.clone();
    ui.world_mut().get_mut::<InventoryScreen>(root).unwrap().view.set_new([item].into_iter().collect());
    ui.frames(2);
    let marker = |ui: &Ui| {
        let cell = inventory(ui, root).1.cell_of(second).unwrap();
        ui.class_of(with_class(ui, cell, "sf-carry-marker")[0])
    };
    assert!(marker(&ui).contains("new"), "{}", marker(&ui));
    ui.tap(GamepadButton::DPadRight);
    assert!(!marker(&ui).contains("new"), "seen: {}", marker(&ui));

    let mut ui = Ui::new();
    let root = open_carry(&mut ui, 0);
    assert_eq!(ui.text_of(carry(&ui, root).name), "Nothing here");
    assert_eq!(carry_verbs(&ui, root), ["Sort", "Back"]);
}

fn inventory(ui: &Ui, root: Entity) -> (&InventoryScreen, &InventoryParts) {
    (
        ui.world().get::<InventoryScreen>(root).unwrap(),
        ui.world().get::<InventoryParts>(root).unwrap(),
    )
}

#[test]
fn inventory_grid_stays_virtual_and_moves_focus() {
    let mut ui = Ui::new();
    let root = open_inventory(&mut ui, 1000);
    let (screen, parts) = inventory(&ui, root);
    let columns = screen.grid.columns();
    // 560 px panel minus padding and scrollbar: several columns of 68 px.
    assert!(columns >= 5, "columns {columns}");
    let cells = parts.cells().count();
    assert!(cells < 120, "{cells} cells for 1000 stacks");
    let pool = parts.pool_len();
    let first = screen
        .view
        .focus()
        .expect("focus starts on the first stack");
    assert_eq!(ui.focus(), parts.cell_of(first));

    // Right, then down a row.
    ui.tap(GamepadButton::DPadRight);
    ui.tap(GamepadButton::DPadDown);
    let visible = visible(&mut ui, root);
    let (screen, parts) = inventory(&ui, root);
    let focused = screen.view.focus().unwrap();
    assert_eq!(
        visible.iter().position(|k| *k == focused),
        Some(columns + 1)
    );
    assert_eq!(ui.focus(), parts.cell_of(focused));
    assert!(
        ui.class_of(parts.cell_of(focused).unwrap())
            .contains("focused")
    );

    // Hold down: the window scrolls, the pool doesn't grow.
    ui.set_button(GamepadButton::DPadDown, true);
    ui.frames(90);
    ui.set_button(GamepadButton::DPadDown, false);
    ui.frames(2);
    let (screen, parts) = inventory(&ui, root);
    assert!(screen.grid.scroll() > 0.0);
    assert!(
        // Scrolled off the top, the window also keeps its overscan rows above (2).
        parts.pool_len() <= pool + 2,
        "pool {} > {pool} + 2",
        parts.pool_len()
    );
    let focused = screen.view.focus().unwrap();
    assert_eq!(
        ui.focus(),
        parts.cell_of(focused),
        "focused cell in the window"
    );

    // RB: next tab (gear); the tab button shows selected.
    ui.tap(GamepadButton::RightTrigger);
    let (screen, parts) = inventory(&ui, root);
    assert_eq!(screen.view.tab(), 1);
    assert!(ui.class_of(parts.tab(1).unwrap()).contains("selected"));
    assert!(ui.text_of(parts.tab(1).unwrap()).starts_with("Gear ("));
}

#[test]
fn inventory_split_dialog_and_pick_up_merge() {
    let mut ui = Ui::new();
    let root = open_inventory(&mut ui, 12);
    // Focus a bread stack (5 pieces): index 2.
    ui.tap(GamepadButton::DPadRight);
    ui.tap(GamepadButton::DPadRight);
    let (screen, _) = inventory(&ui, root);
    let bread = screen.view.focus().unwrap();
    assert_eq!(screen.view.row(bread).unwrap().stack.count, 5);
    let before = screen.view.rows().len();
    // X: split dialog (the host answers with the picker); right adds one; A confirms.
    ui.tap(GamepadButton::West);
    let (screen, parts) = inventory(&ui, root);
    let (_, _, picker) = screen.count_dialog().expect("split dialog open");
    assert_eq!(picker.value(), 2);
    let dialog = parts.split_dialog();
    assert_eq!(
        ui.world().get::<Node>(dialog).unwrap().display,
        Display::Flex
    );
    ui.tap(GamepadButton::DPadRight);
    assert_eq!(inventory(&ui, root).0.count_dialog().unwrap().2.value(), 3);
    ui.tap(GamepadButton::South);
    let (screen, parts) = inventory(&ui, root);
    assert!(screen.count_dialog().is_none());
    assert_eq!(screen.view.rows().len(), before + 1, "a new stack");
    let new = screen.view.focus().unwrap();
    assert_ne!(new, bread, "focus on the split-off stack");
    assert_eq!(screen.view.row(new).unwrap().stack.count, 3);
    assert_eq!(
        ui.world().get::<Node>(dialog).unwrap().display,
        Display::None
    );
    let _ = parts;

    // Y picks the new stack up, then A on the source drops it there: merged back.
    ui.tap(GamepadButton::North);
    assert_eq!(inventory(&ui, root).0.held(), Some(new));
    let source_cell = inventory(&ui, root).1.cell_of(bread).unwrap();
    ui.world_mut().trigger(Activate {
        entity: source_cell,
    });
    ui.frames(2);
    let (screen, _) = inventory(&ui, root);
    assert_eq!(screen.view.rows().len(), before);
    assert_eq!(screen.view.row(bread).unwrap().stack.count, 5);
    assert_eq!(screen.held(), None);
}

#[test]
fn inventory_tooltip_follows_focus_with_comparison() {
    let mut ui = Ui::new();
    let root = open_inventory(&mut ui, 12);
    // Index 4 is a second blade: compared with the worn one.
    for _ in 0..4 {
        ui.tap(GamepadButton::DPadRight);
    }
    ui.frames(2);
    let (screen, parts) = inventory(&ui, root);
    let focused = screen.view.focus().unwrap();
    let tooltip = parts.tooltip().expect("the window's tooltip");
    // Beside the focused cell: same top, just right of it (or left at the screen's edge).
    let rect = |e| {
        let node = ui.world().get::<ComputedNode>(e).unwrap();
        let at = ui.world().get::<UiGlobalTransform>(e).unwrap();
        (
            at.translation - node.size() / 2.0,
            at.translation + node.size() / 2.0,
        )
    };
    let (cell_min, cell_max) = rect(parts.cell_of(focused).unwrap());
    let (tip_min, tip_max) = rect(tooltip);
    assert!(
        (tip_min.y - cell_min.y).abs() < 1.0,
        "{tip_min} vs {cell_min}"
    );
    assert!(
        (tip_min.x - cell_max.x - 8.0).abs() < 1.0 || (cell_min.x - tip_max.x - 8.0).abs() < 1.0,
        "{tip_min}..{tip_max} beside {cell_min}..{cell_max}"
    );
    assert!(screen.compare.is_some());
    let text = ui.text_of(tooltip);
    assert!(text.contains("blade 4"), "{text}");
    let lines: Vec<String> = with_class(&ui, tooltip, "sf-tooltip-line").into_iter().map(|e| ui.text_of(e)).collect();
    assert!(lines.contains(&"one-handed".to_owned()), "its text on a line of its own: {lines:?}");
    assert!(text.contains("damage"), "{text}");
}

fn visible(ui: &mut Ui, root: Entity) -> Vec<sf_rpg::StackId> {
    let mut screen = ui.world_mut().get_mut::<InventoryScreen>(root).unwrap();
    screen.view.visible().to_vec()
}

// ---------------------------------------------------------------- container

#[derive(Resource, Default)]
struct ContainerIntents(Vec<ContainerIntent>);

fn collect_container(mut events: MessageReader<ContainerEvent>, mut out: ResMut<ContainerIntents>) {
    // What moves; the focus is told too.
    out.0.extend(events.read().map(|e| e.intent.clone()).filter(|i| !matches!(i, ContainerIntent::Focused { .. })));
}

fn open_container() -> (Ui, Entity) {
    let mut ui = Ui::with(|app| {
        app.init_resource::<ContainerIntents>()
            .add_systems(Update, collect_container.after(ScreenSystems::Sync));
    });
    let inventory = DemoInventory::new(12);
    let chest = demo::DemoContainer::default();
    let screen = chest.screen(&inventory);
    ui.world_mut().insert_resource(inventory);
    ui.world_mut().insert_resource(chest);
    let root = ui.open("container", screen);
    ui.frames(3);
    (ui, root)
}

fn container(ui: &Ui, root: Entity) -> (&ContainerScreen, &ContainerParts) {
    (
        ui.world().get::<ContainerScreen>(root).unwrap(),
        ui.world().get::<ContainerParts>(root).unwrap(),
    )
}

fn take_container(ui: &mut Ui) -> Vec<ContainerIntent> {
    std::mem::take(&mut ui.world_mut().resource_mut::<ContainerIntents>().0)
}

/// The stack named `name` on `side`.
fn stack_named(ui: &Ui, root: Entity, side: ContainerSide, name: &str) -> sf_rpg::StackId {
    let (screen, _) = container(ui, root);
    screen
        .view(side)
        .rows()
        .iter()
        .find(|(_, r)| r.info.name == name)
        .map_or_else(|| panic!("no {name} on {side:?}"), |(k, _)| *k)
}

#[test]
fn container_lists_both_panes_and_moves_whole_stacks() {
    let (mut ui, root) = open_container();
    let (screen, parts) = container(&ui, root);
    assert_eq!(screen.container.rows().len(), 5);
    assert_eq!(screen.player.rows().len(), 12);
    // Every chest stack has a cell in the left pane, the player's first ones in the right.
    for (stack, row) in screen.container.rows().iter() {
        let cell = parts
            .cell_of(ContainerSide::Container, *stack)
            .unwrap_or_else(|| panic!("{} has no cell", row.info.name));
        let count = if row.stack.count > 1 { row.stack.count.to_string() } else { String::new() };
        assert_eq!(ui.text_of(with_class(&ui, cell, "sf-carry-count")[0]), count, "{}", row.info.name);
        assert_eq!(
            parts.cells(ContainerSide::Player).find(|c| *c == cell),
            None
        );
    }
    let first_player = screen.player.rows().iter().next().map(|(k, _)| *k).unwrap();
    assert!(parts.cell_of(ContainerSide::Player, first_player).is_some());
    // The pad starts in the chest, on its first stack (bread, 5).
    assert_eq!(screen.active(), ContainerSide::Container);
    let bread = stack_named(&ui, root, ContainerSide::Container, "bread");
    let (screen, parts) = container(&ui, root);
    assert_eq!(screen.container.focus(), Some(bread));
    assert_eq!(ui.focus(), parts.cell_of(ContainerSide::Container, bread));
    assert!(ui.text_of(parts.detail()[1]).contains("bread"), "the focused stack is named");
    assert!(
        ui.class_of(parts.pane(ContainerSide::Container))
            .contains("active")
    );

    // A: the whole stack moves to the player.
    ui.tap(GamepadButton::South);
    assert_eq!(
        take_container(&mut ui),
        vec![ContainerIntent::Move {
            from: demo::CHEST,
            to: demo::HOLDER,
            stack: bread,
            count: 5,
        }]
    );
    let (screen, _) = container(&ui, root);
    assert_eq!(screen.container.rows().len(), 4);
    assert_eq!(screen.player.rows().len(), 13);

    // RB: the player pane; a click on one of its cells moves that stack into the chest.
    ui.tap(GamepadButton::RightTrigger);
    let (screen, parts) = container(&ui, root);
    assert_eq!(screen.active(), ContainerSide::Player);
    let focused = screen.player.focus().unwrap();
    assert_eq!(ui.focus(), parts.cell_of(ContainerSide::Player, focused));
    let cell = parts.cell_of(ContainerSide::Player, first_player).unwrap();
    ui.world_mut().trigger(Activate { entity: cell });
    ui.frames(2);
    let count = match take_container(&mut ui).as_slice() {
        [
            ContainerIntent::Move {
                from,
                to,
                stack,
                count,
            },
        ] => {
            assert_eq!(
                (*from, *to, *stack),
                (demo::HOLDER, demo::CHEST, first_player)
            );
            *count
        }
        other => panic!("{other:?}"),
    };
    assert!(count >= 1);
    assert_eq!(container(&ui, root).0.container.rows().len(), 5);

    // B closes.
    ui.tap(GamepadButton::East);
    assert!(
        !ui.world()
            .resource::<ScreenStackRes>()
            .0
            .is_open("container")
    );
}

/// [`open_container`] with `stacks` of the player's and every icon there.
fn open_container_full(stacks: usize) -> (Ui, Entity) {
    let mut ui = Ui::with(|app| {
        app.init_resource::<ContainerIntents>()
            .add_systems(Update, collect_container.after(ScreenSystems::Sync));
        let mut images = app.world_mut().get_resource_or_init::<sf_ui_bevy::RichImages>();
        for name in ["weapon", "armor", "food", "misc", "all", "gear"] {
            images.insert(format!("demo/{name}.png"), Handle::default());
        }
    });
    let mut inventory = DemoInventory::new(stacks);
    inventory.catalog.icons = true;
    let chest = demo::DemoContainer::default();
    let screen = chest.screen(&inventory);
    ui.world_mut().insert_resource(inventory);
    ui.world_mut().insert_resource(chest);
    let root = ui.open("container", screen);
    ui.frames(4);
    (ui, root)
}

/// BG-365: both panes show the bag's cells: icon, count and one marker, no name over a picture, in the bag's size, which
/// follows its option; the focus frame is on the pane in use only.
#[test]
fn container_cells_are_the_bags_and_no_name_covers_a_picture() {
    use crate::inventory::InventoryGridStyle;
    let (mut ui, root) = open_container_full(12);
    assert!(with_class(&ui, root, "sf-inventory-name").is_empty(), "no names in the grids");
    let bound = |ui: &Ui, side| -> Vec<(Entity, sf_rpg::StackId)> {
        container(ui, root).1.cells(side).filter_map(|c| Some((c, ui.world().get::<InventoryCell>(c)?.0?))).collect()
    };
    for (side, stacks) in [(ContainerSide::Container, 5), (ContainerSide::Player, 12)] {
        let cells = bound(&ui, side);
        assert_eq!(cells.len(), stacks);
        let (pane_min, pane_max) = rect_of(&ui, container(&ui, root).1.pane(side));
        for (cell, stack) in cells {
            let row = container(&ui, root).0.view(side).row(stack).unwrap();
            let part = |class: &str| with_class(&ui, cell, class)[0];
            let (icon, marker) = (part("sf-carry-icon"), part("sf-carry-marker"));
            assert!(shown(&ui, icon), "{} has its icon", row.info.name);
            assert_eq!(shown(&ui, marker), row.is_equipped(), "{}: worn", row.info.name);
            let ((icon_min, icon_max), (_, marker_max)) = (rect_of(&ui, icon), rect_of(&ui, marker));
            assert!(!shown(&ui, marker) || marker_max.x <= icon_min.x || marker_max.y <= icon_min.y, "marker over icon");
            let (cell_min, cell_max) = rect_of(&ui, cell);
            assert!((cell_max - cell_min - Vec2::splat(78.0)).length() < 0.5, "the bag's size: {}", cell_max - cell_min);
            assert!(icon_min.cmpge(cell_min).all() && icon_max.cmple(cell_max).all(), "icon inside its cell");
            assert!(cell_min.x >= pane_min.x && cell_max.x <= pane_max.x, "cell inside its pane");
        }
    }
    let frames = |ui: &Ui| with_class(ui, root, "sf-carry-focus").into_iter().filter(|f| shown(ui, *f)).collect::<Vec<_>>();
    for button in [GamepadButton::LeftTrigger, GamepadButton::RightTrigger] {
        ui.tap(button);
        let (screen, parts) = container(&ui, root);
        let side = screen.active();
        let cell = parts.cell_of(side, screen.view(side).focus().unwrap()).unwrap();
        let shown = frames(&ui);
        assert_eq!(shown.len(), 1, "one frame on {side:?}");
        assert!((rect_of(&ui, cell).0 - rect_of(&ui, shown[0]).0).length() < 1.5);
    }
    let (min, max) = rect_of(&ui, root);
    assert!((min + max - TARGET.as_vec2()).length() < 2.0, "in the middle of the screen: {min}..{max}");

    ui.world_mut().resource_mut::<InventoryGridStyle>().quiet_cell *= 1.5;
    ui.frames(4);
    let (min, max) = rect_of(&ui, bound(&ui, ContainerSide::Container)[0].0);
    assert!((max.x - min.x - 117.0).abs() < 1.5, "the item size option acts here too: {}", max.x - min.x);
}

/// A press on a cell moves nothing: it may become a drag to the other pane, which moves the stack once.
#[test]
fn container_a_press_may_become_a_drag() {
    use bevy::picking::events::{PointerDragDrop, PointerDragStart, PointerPress};
    use bevy::picking::pointer::PointerButton;
    let (mut ui, root) = open_container_full(12);
    let bread = stack_named(&ui, root, ContainerSide::Container, "bread");
    let cell = container(&ui, root).1.cell_of(ContainerSide::Container, bread).unwrap();
    let onto = container(&ui, root).1.pane(ContainerSide::Player);
    let (pointer, hit) = pointer_hit(&mut ui);
    let button = PointerButton::Primary;
    ui.world_mut().trigger(PointerPress { entity: cell, pointer: pointer.clone(), hit: hit.clone(), button, count: 1 });
    ui.frames(2);
    assert!(take_container(&mut ui).is_empty(), "pressed, not let go");
    ui.world_mut().trigger(PointerDragStart { entity: cell, pointer: pointer.clone(), button, hit: hit.clone() });
    ui.frames(1);
    assert_eq!(container(&ui, root).0.held(), Some((ContainerSide::Container, bread)));
    ui.world_mut().trigger(PointerDragDrop { entity: onto, pointer, button, dropped: cell, hit });
    ui.frames(2);
    let moved = ContainerIntent::Move { from: demo::CHEST, to: demo::HOLDER, stack: bread, count: 5 };
    assert_eq!(take_container(&mut ui), vec![moved]);
}

/// The wheel glides and a scrollbar drags its own pane only; the pointer never scrolls.
#[test]
fn container_each_pane_scrolls_alone_and_hover_never_does() {
    use bevy::picking::events::PointerPress;
    use bevy::picking::pointer::PointerButton;
    let (mut ui, root) = open_container_full(1000);
    ui.tap(GamepadButton::RightTrigger);
    let scroll = |ui: &Ui| container(ui, root).0.grids.each_ref().map(sf_ui_inventory::InventoryGrid::scroll);
    let row = container(&ui, root).0.grids[1].cell_extent();
    ui.world_mut().write_message(bevy::input::mouse::MouseWheel {
        unit: bevy::input::mouse::MouseScrollUnit::Line,
        x: 0.0,
        y: -1.5,
        window: Entity::PLACEHOLDER,
        phase: bevy::input::touch::TouchPhase::Moved,
    });
    ui.frames(1);
    assert!(scroll(&ui)[1] > 0.0 && scroll(&ui)[1] < row, "on its way: {:?}", scroll(&ui));
    ui.frames(60);
    let at = scroll(&ui);
    assert!(at[0] == 0.0 && (at[1] - 1.5 * row).abs() < 0.01, "a row and a half: {at:?} of {row}");
    // Every cell of the window, the half visible ones too.
    let cells: Vec<Entity> = container(&ui, root).1.cells(ContainerSide::Player).collect();
    assert!(cells.len() < 100, "{} cells for 1000 stacks", cells.len());
    for cell in cells {
        hover(&mut ui, cell);
        assert!((scroll(&ui)[1] - at[1]).abs() < 0.01, "hover scrolled");
    }
    let track = with_class(&ui, container(&ui, root).1.pane(ContainerSide::Player), "sf-carry-scroll")[0];
    let (top, bottom) = rect_of(&ui, track);
    let y = |share: f32| Vec2::new(top.x + 2.0, top.y + (bottom.y - top.y) * share);
    let (mut pointer, hit) = pointer_hit(&mut ui);
    let button = PointerButton::Primary;
    pointer.position = y(0.5);
    ui.world_mut().trigger(PointerPress { entity: track, pointer: pointer.clone(), hit, button, count: 1 });
    ui.frames(2);
    let thumb = |ui: &Ui| container(ui, root).0.grids[1].thumb().unwrap();
    let (start, length) = thumb(&ui);
    assert!((start + length / 2.0 - 0.5).abs() < 0.01, "pressed: {start} {length}");
    pointer.position = y(1.4);
    ui.world_mut().trigger(PointerDrag { entity: track, pointer, button, distance: Vec2::ZERO, delta: Vec2::ZERO });
    ui.frames(2);
    assert!((thumb(&ui).0 + length - 1.0).abs() < 0.01, "dragged to the end: {:?}", thumb(&ui));
    assert!(scroll(&ui)[0].abs() < 0.01, "the other pane stays");
    // The focused stack went out of view: Confirm neither closes the window nor moves anything; a direction finds it again.
    {
        let ui = &mut ui;
        ui.world_mut().get_mut::<ContainerScreen>(root).unwrap().grids[1].scroll_to(0.0);
        let first = container(ui, root).0.player.rows().iter().next().map(|(k, _)| *k);
        ui.world_mut().get_mut::<ContainerScreen>(root).unwrap().player.set_focus(first);
        ui.frames(3);
        ui.world_mut().get_mut::<ContainerScreen>(root).unwrap().grids[1].scroll_thumb_to(1.0);
        ui.frames(3);
    }
    let focused = container(&ui, root).0.player.focus().unwrap();
    assert_eq!(container(&ui, root).1.cell_of(ContainerSide::Player, focused), None, "out of view");
    ui.tap(GamepadButton::South);
    assert!(ui.world().resource::<ScreenStackRes>().0.is_open("container"), "still open");
    assert!(take_container(&mut ui).is_empty());
    ui.tap(GamepadButton::West);
    assert!(take_container(&mut ui).is_empty() && container(&ui, root).0.count_dialog().is_none(), "nor does \"how many\" act on it");
    ui.tap(GamepadButton::DPadDown);
    let (screen, parts) = container(&ui, root);
    assert!(parts.cell_of(ContainerSide::Player, screen.player.focus().unwrap()).is_some(), "in view again");
}

/// The rows just outside the pane stay bound, clipped. What the player does not see there, no button moves.
#[test]
fn a_stack_one_or_two_rows_out_of_view_is_left_alone() {
    let (mut ui, root) = open_container_full(1000);
    ui.tap(GamepadButton::RightTrigger);
    // Rows scrolled past, and whether the first one is still seen.
    for (rows, seen) in [(0.0, true), (0.3, true), (0.8, false), (1.0, false), (2.0, false), (5.0, false)] {
        // The first stack now: one that was seen went to the other side.
        let first = {
            let mut screen = ui.world_mut().get_mut::<ContainerScreen>(root).unwrap();
            let first = screen.player.visible()[0];
            screen.player.set_focus(Some(first));
            first
        };
        ui.frames(3);
        {
            let mut screen = ui.world_mut().get_mut::<ContainerScreen>(root).unwrap();
            let to = rows * screen.grids[1].cell_extent();
            screen.grids[1].scroll_to(to);
        }
        ui.frames(3);
        take_container(&mut ui);
        assert_eq!(container(&ui, root).0.player.focus(), Some(first), "{rows} rows: the focus stays");
        let cell = container(&ui, root).1.cell_of(ContainerSide::Player, first);
        assert_eq!(ui.focus().is_some() && ui.focus() == cell, seen, "{rows} rows: what Confirm acts on");
        // The panel stands still: it goes on naming the focused item, but no key is offered for one out of view.
        let (screen, parts) = container(&ui, root);
        assert_eq!(ui.text_of(parts.detail()[1]), screen.player.row(first).unwrap().info.name, "{rows} rows: the panel");
        let offered = loot::footer(&ui, root).contains(&"Put".to_owned());
        assert_eq!(offered, seen, "{rows} rows: the line's Put");
        ui.tap(GamepadButton::West);
        let acted = container(&ui, root).0.count_dialog().is_some() || !take_container(&mut ui).is_empty();
        assert_eq!(acted, seen, "{rows} rows: how many");
        ui.world_mut().get_mut::<ContainerScreen>(root).unwrap().count = None;
        ui.frames(2);
        if !seen {
            ui.tap(GamepadButton::South);
            assert!(take_container(&mut ui).is_empty(), "{rows} rows: Confirm");
            let bound = container(&ui, root).1.cell_of(ContainerSide::Player, first).is_some();
            assert_eq!(bound, rows < 3.0, "{rows} rows: two stay bound past the edge, a released row's cells are nobody's");
        }
    }
}

/// What taking would steal is said in words and marked for the theme, and only while it holds.
#[test]
fn an_owned_container_says_so_and_offers_to_steal_all() {
    let (mut ui, root) = open_container();
    let said = |ui: &Ui| {
        let parts = container(ui, root).1;
        let class = |e: Entity| ui.world().get::<sf_ui_css::UiClass>(e).unwrap().0.split(' ').any(|c| c == "owned");
        let all = loot::footer(ui, root).into_iter().find(|w| w.ends_with("all")).unwrap();
        ([ui.text_of(parts.title(ContainerSide::Container)), all], class(parts.pane(ContainerSide::Container)))
    };
    let (plain, pane) = said(&ui);
    assert!(!pane && plain[1] == "Take all", "{plain:?}");
    ui.world_mut().get_mut::<ContainerScreen>(root).unwrap().owned = true;
    ui.frames(2);
    assert_eq!(said(&ui), ([format!("{} (not yours)", plain[0]), "Steal all".into()], true));
    ui.world_mut().get_mut::<ContainerScreen>(root).unwrap().owned = false;
    ui.frames(2);
    assert_eq!(said(&ui), (plain, false));
}

#[test]
fn a_container_with_a_limit_shows_what_it_holds_of_it() {
    let (mut ui, root) = open_container();
    let said = |ui: &Ui| ui.text_of(container(ui, root).1.capacity_text());
    assert_eq!(said(&ui), "", "no limit, nothing said");
    let held = {
        let mut screen = ui.world_mut().get_mut::<ContainerScreen>(root).unwrap();
        screen.container.set_capacity(Some(300.0));
        screen.container.encumbrance().carried
    };
    ui.frames(2);
    let tenths = format!("{held:.1}");
    assert_eq!(said(&ui), format!("Weight {}/300", tenths.trim_end_matches(".0")));
}

#[test]
fn container_asks_how_many_and_takes_all() {
    let (mut ui, root) = open_container();
    let trinket = stack_named(&ui, root, ContainerSide::Container, "trinket 902");
    ui.world_mut()
        .get_mut::<ContainerScreen>(root)
        .unwrap()
        .container
        .set_focus(Some(trinket));
    ui.frames(2);
    // X on a stack of 3: the count dialog, starting at all of it; left takes one off; A confirms.
    ui.tap(GamepadButton::West);
    let (screen, parts) = container(&ui, root);
    let (side, stack, picker) = *screen.count_dialog().expect("count dialog open");
    assert_eq!(
        (side, stack, picker.value()),
        (ContainerSide::Container, trinket, 3)
    );
    let dialog = parts.count_dialog();
    assert_eq!(
        ui.world().get::<Node>(dialog).unwrap().display,
        Display::Flex
    );
    assert!(
        take_container(&mut ui).is_empty(),
        "nothing moves before the count"
    );
    ui.tap(GamepadButton::DPadLeft);
    assert_eq!(container(&ui, root).0.count_dialog().unwrap().2.value(), 2);
    ui.tap(GamepadButton::South);
    assert_eq!(
        take_container(&mut ui),
        vec![ContainerIntent::Move {
            from: demo::CHEST,
            to: demo::HOLDER,
            stack: trinket,
            count: 2,
        }]
    );
    let (screen, parts) = container(&ui, root);
    assert!(screen.count_dialog().is_none());
    assert_eq!(screen.container.row(trinket).unwrap().stack.count, 1);
    assert_eq!(
        ui.world()
            .get::<Node>(parts.count_dialog())
            .unwrap()
            .display,
        Display::None
    );

    // X on a single piece moves it at once.
    let helm = stack_named(&ui, root, ContainerSide::Container, "helm 903");
    ui.world_mut()
        .get_mut::<ContainerScreen>(root)
        .unwrap()
        .container
        .set_focus(Some(helm));
    ui.frames(2);
    ui.tap(GamepadButton::West);
    assert!(container(&ui, root).0.count_dialog().is_none());
    assert_eq!(
        take_container(&mut ui),
        vec![ContainerIntent::Move {
            from: demo::CHEST,
            to: demo::HOLDER,
            stack: helm,
            count: 1,
        }]
    );

    // Y: one take-all intent; the emptied chest hands the pad to the player pane.
    ui.tap(GamepadButton::North);
    assert_eq!(
        take_container(&mut ui),
        vec![ContainerIntent::TakeAll {
            from: demo::CHEST,
            to: demo::HOLDER,
        }]
    );
    ui.frames(1);
    let (screen, parts) = container(&ui, root);
    assert!(screen.container.rows().is_empty());
    assert_eq!(screen.player.rows().len(), 12 + 5);
    assert_eq!(screen.active(), ContainerSide::Player);
    // Its grid rows are all hidden.
    let shown = |e: Entity| {
        ui.world()
            .get::<Node>(e)
            .is_some_and(|n| n.display != Display::None)
    };
    let row_of = |cell: Entity| ui.world().get::<ChildOf>(cell).unwrap().parent();
    assert!(
        parts
            .cells(ContainerSide::Container)
            .all(|c| !shown(row_of(c)) || !shown(c))
    );
    // The take-all button does nothing on an empty chest.
    ui.tap(GamepadButton::North);
    ui.frames(1);
    assert!(take_container(&mut ui).is_empty());
}

// ---------------------------------------------------------------- journal

fn open_journal(ui: &mut Ui) -> Entity {
    ui.world_mut().insert_resource(demo::world(14, 30));
    let screen = JournalScreen::new(Alphabet::default(), 2, JournalSeen::default());
    let root = ui.open("journal", JournalUi::new(screen));
    ui.frames(3);
    root
}

fn journal(ui: &Ui, root: Entity) -> (&JournalUi, &JournalParts) {
    (
        ui.world().get::<JournalUi>(root).unwrap(),
        ui.world().get::<JournalParts>(root).unwrap(),
    )
}

fn fragments(ui: &mut Ui) -> Vec<(Entity, usize)> {
    let mut q = ui.world_mut().query::<(Entity, &JournalFragment)>();
    q.iter(ui.world()).map(|(e, f)| (e, f.0)).collect()
}

#[derive(Resource, Default)]
struct SeenEvents(usize);

#[test]
fn journal_paginates_on_real_layout_and_turns_pages() {
    let mut ui = Ui::new();
    ui.app.init_resource::<SeenEvents>().add_systems(
        Update,
        |mut r: MessageReader<JournalSeenChanged>, mut n: ResMut<SeenEvents>| {
            n.0 += r.read().count();
        },
    );
    let root = open_journal(&mut ui);
    let (ui_state, _) = journal(&ui, root);
    let pages = ui_state.screen.page_count();
    assert!(
        pages >= 3,
        "14 long entries make several pages, got {pages}"
    );
    // The journal opens at its last spread (newest entries).
    assert_eq!(
        ui_state.screen.spread_index() + 1,
        ui_state.screen.spread_count()
    );
    let drawn = fragments(&mut ui);
    assert!(!drawn.is_empty());
    // Every drawn slice fits its page body (the measure is the drawing engine's).
    let (_, parts) = journal(&ui, root);
    for body in parts.bodies() {
        let body_node = ui.world().get::<ComputedNode>(body).unwrap();
        let mut content = 0.0;
        for child in ui.world().get::<Children>(body).into_iter().flatten() {
            content += ui.world().get::<ComputedNode>(*child).unwrap().size().y;
        }
        assert!(
            content <= body_node.size().y + 1.0,
            "{content} > {}",
            body_node.size().y
        );
    }

    // LB: previous spread; the new markers of the spread left are cleared (an event out).
    ui.tap(GamepadButton::LeftTrigger);
    let (state, _) = journal(&ui, root);
    assert_eq!(state.screen.spread_index() + 2, state.screen.spread_count());
    assert_eq!(ui.world().resource::<SeenEvents>().0, 1);
    assert!(
        fragments(&mut ui)
            .iter()
            .all(|(e, _)| !drawn.iter().any(|(d, _)| d == e))
    );

    // A smaller page re-paginates and keeps the place (same first block).
    let before = journal(&ui, root).0.screen.visible_pages()[0].slices[0].block;
    for body in journal(&ui, root).1.bodies() {
        let leaf = ui.world().get::<ChildOf>(body).unwrap().parent();
        ui.world_mut().get_mut::<Node>(leaf).unwrap().height = Val::Px(300.0);
    }
    ui.frames(3);
    let (state, _) = journal(&ui, root);
    assert!(state.screen.page_count() > pages, "more, shorter pages");
    // The block that started the spread is still on screen.
    let visible: Vec<usize> = state
        .screen
        .visible_pages()
        .iter()
        .flat_map(|p| p.slices.iter().map(|s| s.block))
        .collect();
    assert!(
        visible.contains(&before),
        "place kept: {before} not in {visible:?}"
    );
}

#[test]
fn journal_indexes_open_quests_and_topics() {
    let mut ui = Ui::new();
    let root = open_journal(&mut ui);
    let (state, parts) = journal(&ui, root);
    assert_eq!(state.panel(), JournalPanel::Quests);
    // Active quests: two of three (one finished).
    let quests: Vec<_> = parts.rows().map(|(k, e)| (k.clone(), e)).collect();
    assert_eq!(quests.len(), 2, "{quests:?}");
    let (quest, row) = quests[0].clone();
    ui.world_mut().trigger(Activate { entity: row });
    ui.frames(2);
    let (state, parts) = journal(&ui, root);
    assert_eq!(
        state.screen.content(),
        &sf_rpg_ui::BookContent::Quest(quest.clone())
    );
    assert!(ui.class_of(parts.row(&quest).unwrap()).contains("selected"));
    assert_eq!(parts.row(&quest), Some(row), "row kept");

    // Context1 (X): the quests, then the topic index; letter tabs, empty ones disabled.
    ui.tap(GamepadButton::West);
    ui.tap(GamepadButton::West);
    let (state, parts) = journal(&ui, root);
    assert_eq!(state.panel(), JournalPanel::Topics);
    assert_eq!(parts.rows().count(), 30);
    let z = parts.letter("Z").unwrap();
    assert!(ui.world().get::<bevy_ui::InteractionDisabled>(z).is_some());
    let r = parts.letter("R").unwrap();
    ui.world_mut().trigger(Activate { entity: r });
    ui.frames(2);
    let (_, parts) = journal(&ui, root);
    let rows: Vec<String> = parts.rows().map(|(k, _)| k.as_str().to_owned()).collect();
    assert!(rows.iter().all(|t| t.starts_with('r')), "{rows:?}");
    let (topic, row) = parts.rows().next().map(|(k, e)| (k.clone(), e)).unwrap();
    ui.world_mut().trigger(Activate { entity: row });
    ui.frames(2);
    assert_eq!(
        journal(&ui, root).0.screen.content(),
        &sf_rpg_ui::BookContent::Topic(topic)
    );
}

// ---------------------------------------------------------------- keybinds

fn open_keybinds(ui: &mut Ui) -> Entity {
    let root = ui.open("keybinds", KeybindsScreen::new(Some("ui")));
    ui.frames(2);
    root
}

#[test]
fn keybinds_capture_conflict_and_grid_focus() {
    let mut ui = Ui::new();
    let root = open_keybinds(&mut ui);
    let parts = ui.world().get::<KeybindsParts>(root).unwrap();
    let confirm = sf_ui_bevy::UiAction::Confirm.id();
    let confirm_row = parts.row(&confirm).unwrap();
    let up = sf_ui_bevy::UiAction::NavUp.id();
    let up_kbm = parts.slot_cell(&up, sf_ui::Device::Kbm, 0).unwrap();
    assert_eq!(ui.focus(), Some(up_kbm), "first cell of the first row");
    assert!(ui.text_of(up_kbm).contains("Up"), "{}", ui.text_of(up_kbm));
    let up_pad = parts.slot_cell(&up, sf_ui::Device::Gamepad, 0).unwrap();

    // Right x2: past the empty second keyboard slot to the gamepad slot.
    ui.tap(GamepadButton::DPadRight);
    ui.tap(GamepadButton::DPadRight);
    assert_eq!(ui.focus(), Some(up_pad));
    assert_eq!(ui.text_of(up_pad), "D-pad Up");
    // Down x6 (over the two stick rows, which have no keyboard slots): confirm, same column.
    for _ in 0..6 {
        ui.tap(GamepadButton::DPadDown);
    }
    let pad_confirm = ui
        .world()
        .get::<KeybindsParts>(root)
        .unwrap()
        .slot_cell(&confirm, sf_ui::Device::Gamepad, 0)
        .unwrap();
    assert_eq!(ui.focus(), Some(pad_confirm));
    assert_eq!(ui.text_of(pad_confirm), "A");

    // A starts a capture (the A that started it is not captured); the overlay shows.
    ui.tap(GamepadButton::South);
    assert!(ui.world().resource::<UiRebinder>().0.capturing().is_some());
    let overlay = ui.world().get::<KeybindsParts>(root).unwrap().overlay();
    assert_eq!(
        ui.world().get::<Node>(overlay).unwrap().display,
        Display::Flex
    );
    // RT is free in the UI context: applied at once; the row redraws in place.
    ui.tap(GamepadButton::RightTrigger2);
    ui.frames(2);
    let parts = ui.world().get::<KeybindsParts>(root).unwrap();
    assert_eq!(parts.row(&confirm), Some(confirm_row), "row entity kept");
    let pad_confirm = parts
        .slot_cell(&confirm, sf_ui::Device::Gamepad, 0)
        .unwrap();
    let lt = sf_ui::glyph("pad:RightTrigger2", sf_ui::PadFamily::Xbox)
        .unwrap()
        .label;
    assert_eq!(ui.text_of(pad_confirm), lt);
    assert!(ui.class_of(confirm_row).contains("modified"));
    assert_eq!(
        ui.world().get::<Node>(overlay).unwrap().display,
        Display::None
    );
    let keymap = &ui.world().resource::<UiKeymap>().0;
    assert_eq!(
        keymap.bound(&confirm, sf_ui::Device::Gamepad),
        ["pad:RightTrigger2"]
    );

    // Capture again with B (back's): a conflict question takes focus.
    let cell = ui.focus().unwrap();
    ui.world_mut().trigger(Activate { entity: cell });
    ui.frames(2);
    ui.tap(GamepadButton::East);
    ui.frames(1);
    assert!(ui.world().resource::<UiRebinder>().0.pending().is_some());
    let parts = ui.world().get::<KeybindsParts>(root).unwrap();
    let choices = parts.choice_buttons().to_vec();
    assert_eq!(ui.focus(), Some(choices[3]), "the harmless answer has the focus");
    assert!(
        ui.text_of(parts.overlay())
            .contains("is already used for Back")
    );
    // Confirm (on RT now) cancels. The binding stays RT, focus returns to the cell.
    ui.tap(GamepadButton::RightTrigger2);
    assert!(ui.world().resource::<UiRebinder>().0.pending().is_none());
    assert_eq!(ui.focus(), Some(cell));
    let keymap = &ui.world().resource::<UiKeymap>().0;
    assert_eq!(
        keymap.bound(&confirm, sf_ui::Device::Gamepad),
        ["pad:RightTrigger2"]
    );
}

// ---------------------------------------------------------------- save/load

#[derive(Resource, Default)]
struct Choices(Vec<SaveLoadChoice>);

fn collect_choices(mut events: MessageReader<SaveLoadEvent>, mut out: ResMut<Choices>) {
    out.0.extend(events.read().map(|e| e.choice.clone()));
}

fn saves_ui() -> Ui {
    Ui::with(|app| {
        app.init_resource::<Choices>()
            .add_systems(Update, collect_choices.after(ScreenSystems::Sync));
    })
}

/// Three saves in shuffled order (newest: "b"), the oldest unreadable.
fn saves(mode: SaveLoadMode) -> SaveLoadModel {
    let mut old = SaveEntryView::new("000001-manual", 1, "Old");
    old.damaged = true;
    let mut quick = SaveEntryView::new("000007-quick", 7, "Harbour");
    quick.reason_label = "Quicksave".into();
    quick.subtitle = "Harbour, 2 h 10 min".into();
    SaveLoadModel {
        mode,
        entries: vec![SaveEntryView::new("000004-manual", 4, "Tower"), old, quick],
        can_delete: true,
        pictures: true,
        new_name: "Save 8".into(),
    }
}

fn open_saveload(ui: &mut Ui, model: SaveLoadModel) -> Entity {
    let root = ui.open("saveload", SaveLoadScreen::new(model));
    ui.frames(2);
    root
}

fn saveload(ui: &Ui, root: Entity) -> (&SaveLoadScreen, &saveload::SaveLoadParts) {
    (
        ui.world().get::<SaveLoadScreen>(root).unwrap(),
        ui.world().get::<saveload::SaveLoadParts>(root).unwrap(),
    )
}

fn entry(id: &str) -> SaveLoadRow {
    SaveLoadRow::Entry(id.into())
}

fn take_choices(ui: &mut Ui) -> Vec<SaveLoadChoice> {
    std::mem::take(&mut ui.world_mut().resource_mut::<Choices>().0)
}

fn tap_key(ui: &mut Ui, key: KeyCode) {
    ui.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(key);
    ui.app.update();
    ui.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(key);
    ui.frames(2);
}

/// The right column is about the chosen save: its title, its facts, its picture once that is there. Without a picture, or with
/// pictures switched off, no empty frame stands there.
#[test]
fn saveload_shows_the_facts_and_the_picture_of_the_chosen_save() {
    let mut ui = saves_ui();
    let mut model = saves(SaveLoadMode::Load);
    model.entries[0].facts = vec![("Level".into(), "4".into())];
    let root = open_saveload(&mut ui, model);
    let detail = saveload(&ui, root).1.detail();
    let pictures = |ui: &Ui| {
        let children = ui.world().get::<Children>(detail).unwrap();
        children.iter().filter_map(|c| ui.world().get::<ImageNode>(c)).map(|n| n.image.clone()).collect::<Vec<_>>()
    };
    let image = ui.world_mut().resource_mut::<Assets<Image>>().add(Image::default());
    let screen = |ui: &mut Ui, change: &dyn Fn(&mut SaveLoadModel)| {
        change(&mut ui.world_mut().get_mut::<SaveLoadScreen>(root).unwrap().model);
        ui.frames(2);
    };
    let focus = ui.focus();
    screen(&mut ui, &|m| m.entries[0].thumbnail = Some(image.clone()));
    assert!(ui.text_of(detail).contains("Harbour") && pictures(&ui).is_empty(), "the newest is chosen, the picture is another's");
    assert_eq!(ui.focus(), focus);
    ui.tap(GamepadButton::DPadDown);
    let text = ui.text_of(detail);
    assert!(text.contains("Tower") && text.contains("Level") && text.contains('4'), "{text}");
    assert_eq!(pictures(&ui), [image]);
    screen(&mut ui, &|m| m.pictures = false);
    assert!(pictures(&ui).is_empty());
}

/// Right goes from a row to the buttons that are on, left from them back to the same row, never to another save.
#[test]
fn saveload_goes_to_the_buttons_and_back_to_the_same_save() {
    let mut ui = saves_ui();
    let root = open_saveload(&mut ui, SaveLoadModel { can_delete: false, ..saves(SaveLoadMode::Load) });
    ui.tap(GamepadButton::DPadDown);
    let row = ui.focus();
    let [load, _] = saveload(&ui, root).1.buttons();
    for (key, at) in [(GamepadButton::DPadRight, Some(load)), (GamepadButton::DPadRight, Some(load)), (GamepadButton::DPadLeft, row)] {
        ui.tap(key);
        assert_eq!(ui.focus(), at);
        assert_eq!(saveload(&ui, root).0.selected(), Some(&entry("000004-manual")));
    }
    for _ in 0..5 {
        ui.tap(GamepadButton::DPadDown);
    }
    assert_eq!(ui.focus(), saveload(&ui, root).1.row(&entry("000001-manual")), "down ends on the last save");
}

#[test]
fn saveload_lists_newest_first_and_shows_the_empty_state() {
    let mut ui = saves_ui();
    let root = open_saveload(&mut ui, saves(SaveLoadMode::Load));
    let (screen, parts) = saveload(&ui, root);
    let order = vec![
        entry("000007-quick"),
        entry("000004-manual"),
        entry("000001-manual"),
    ];
    assert_eq!(parts.order(), order.as_slice());
    let rows: Vec<Entity> = order.iter().map(|k| parts.row(k).unwrap()).collect();
    let list = ui.world().get::<ChildOf>(rows[0]).unwrap().parent();
    assert_eq!(
        ui.world().get::<Children>(list).unwrap().to_vec(),
        rows,
        "row entities in list order"
    );
    let first = ui.text_of(rows[0]);
    assert!(
        first.contains("Harbour") && first.contains("Quicksave"),
        "{first}"
    );
    assert!(ui.text_of(rows[2]).contains("Damaged save"));
    assert_eq!(ui.focus(), Some(rows[0]), "focus starts on the newest save");
    assert_eq!(screen.selected(), Some(&order[0]));
    assert!(ui.class_of(rows[0]).contains("selected"));
    let empty = parts.empty_label();
    let primary = parts.buttons()[0];
    assert_eq!(ui.text_of(primary), "Load");
    assert_eq!(
        ui.world().get::<Node>(empty).unwrap().display,
        Display::None
    );

    // The unreadable save can be chosen: the app answers with an offer, asked with Cancel focused.
    ui.tap(GamepadButton::DPadDown);
    ui.tap(GamepadButton::DPadDown);
    assert_eq!(ui.focus(), Some(rows[2]));
    assert!(!ui.class_of(primary).contains("disabled"));
    assert!(!ui.class_of(rows[0]).contains("selected"));
    ui.tap(GamepadButton::South);
    assert_eq!(take_choices(&mut ui), [SaveLoadChoice::Load("000001-manual".into())]);
    for (go_left, sent) in [(false, vec![]), (true, vec![SaveLoadChoice::Load("backup".into())])] {
        ui.world_mut().get_mut::<SaveLoadScreen>(root).unwrap().offer("backup", "Load the backup instead?");
        ui.frames(2);
        let (screen, parts) = saveload(&ui, root);
        assert_eq!(screen.focus(), SaveLoadFocus::Confirm(1));
        assert!(ui.text_of(parts.overlay()).contains("Load the backup instead?"));
        if go_left {
            ui.tap(GamepadButton::DPadLeft);
        }
        ui.tap(GamepadButton::South);
        assert_eq!(take_choices(&mut ui), sent);
    }

    // A new listing: rows kept by id, the vanished selection falls back; then none at all.
    let mut model = saves(SaveLoadMode::Load);
    model.entries.retain(|e| !e.damaged);
    ui.world_mut()
        .get_mut::<SaveLoadScreen>(root)
        .unwrap()
        .model = model;
    ui.frames(2);
    let (_, parts) = saveload(&ui, root);
    assert_eq!(parts.row(&order[0]), Some(rows[0]), "row kept");
    assert_eq!(ui.focus(), Some(rows[1]), "focus on the last row left");
    ui.world_mut()
        .get_mut::<SaveLoadScreen>(root)
        .unwrap()
        .model
        .entries
        .clear();
    ui.frames(2);
    let (_, parts) = saveload(&ui, root);
    assert!(parts.order().is_empty());
    assert_eq!(
        ui.world().get::<Node>(empty).unwrap().display,
        Display::Flex
    );
    assert_eq!(ui.text_of(empty), "No saves yet.");
    let footer = ui.world().get::<ChildOf>(parts.buttons()[0]).unwrap().parent();
    assert_eq!(ui.world().get::<Node>(footer).unwrap().display, Display::None, "nothing to load or delete");
    assert_eq!(ui.focus(), None, "nothing to stand on");
    for key in [GamepadButton::DPadDown, GamepadButton::DPadRight, GamepadButton::South, GamepadButton::West] {
        ui.tap(key);
    }
    assert!(take_choices(&mut ui).is_empty());
    ui.tap(GamepadButton::East);
    assert_eq!(take_choices(&mut ui), [SaveLoadChoice::Back], "a pad finds the way out of the empty list");

    // Save mode: "New save" with its generated name heads the list.
    let mut ui = saves_ui();
    let root = open_saveload(&mut ui, saves(SaveLoadMode::Save));
    let (_, parts) = saveload(&ui, root);
    assert_eq!(parts.order()[0], SaveLoadRow::New);
    assert_eq!(parts.order()[1], order[0]);
    let new = parts.row(&SaveLoadRow::New).unwrap();
    let text = ui.text_of(new);
    assert!(text.contains("New save") && text.contains("Save 8") && !text.contains('('), "{text}");
    assert_eq!(ui.text_of(parts.buttons()[0]), "Save");
}

#[test]
fn saveload_confirm_loads_saves_and_asks_before_overwriting() {
    let mut ui = saves_ui();
    let root = open_saveload(&mut ui, saves(SaveLoadMode::Load));
    // Down one, confirm: load the second-newest.
    ui.tap(GamepadButton::DPadDown);
    ui.tap(GamepadButton::South);
    assert_eq!(
        take_choices(&mut ui),
        vec![SaveLoadChoice::Load("000004-manual".into())]
    );
    // Pointer: a click selects, a second click on the selected row loads.
    let newest = saveload(&ui, root).1.row(&entry("000007-quick")).unwrap();
    ui.world_mut().trigger(Activate { entity: newest });
    ui.frames(1);
    assert!(take_choices(&mut ui).is_empty());
    assert_eq!(ui.focus(), Some(newest));
    ui.world_mut().trigger(Activate { entity: newest });
    ui.frames(1);
    assert_eq!(
        take_choices(&mut ui),
        vec![SaveLoadChoice::Load("000007-quick".into())]
    );

    // Save mode: confirm on "New save" sends the generated name.
    let mut ui = saves_ui();
    let root = open_saveload(&mut ui, saves(SaveLoadMode::Save));
    ui.tap(GamepadButton::South);
    assert_eq!(
        take_choices(&mut ui),
        vec![SaveLoadChoice::New("Save 8".into())]
    );
    // Overwrite asks first, with cancel focused.
    ui.tap(GamepadButton::DPadDown);
    ui.tap(GamepadButton::South);
    assert!(take_choices(&mut ui).is_empty());
    let (screen, parts) = saveload(&ui, root);
    assert_eq!(
        screen.pending(),
        Some(&SaveLoadChoice::Overwrite("000007-quick".into()))
    );
    let [yes, cancel] = parts.confirm_buttons();
    let overlay = parts.overlay();
    assert_eq!(ui.focus(), Some(cancel));
    assert_eq!(
        ui.world().get::<Node>(overlay).unwrap().display,
        Display::Flex
    );
    assert!(ui.text_of(overlay).contains("Overwrite \"Harbour\"?"));
    ui.tap(GamepadButton::DPadLeft);
    assert_eq!(ui.focus(), Some(yes));
    ui.tap(GamepadButton::South);
    assert_eq!(
        take_choices(&mut ui),
        vec![SaveLoadChoice::Overwrite("000007-quick".into())]
    );
    let (screen, parts) = saveload(&ui, root);
    assert_eq!(screen.pending(), None);
    assert_eq!(
        ui.world().get::<Node>(overlay).unwrap().display,
        Display::None
    );
    assert_eq!(ui.focus(), parts.row(&entry("000007-quick")), "focus back");
}

/// A save written over moves to the top of the list: the focus goes with it, and never lands on the save that takes its row.
#[test]
fn saveload_keeps_the_same_save_focused_when_the_list_is_filled_again() {
    let mut ui = saves_ui();
    let root = open_saveload(&mut ui, saves(SaveLoadMode::Save));
    // New, "000007-quick", "000004-manual", "000001-manual".
    for _ in 0..3 {
        ui.tap(GamepadButton::DPadDown);
    }
    assert_eq!(saveload(&ui, root).0.selected(), Some(&entry("000001-manual")));
    let mut screen = ui.world_mut().get_mut::<SaveLoadScreen>(root).unwrap();
    screen.model.entries.iter_mut().find(|e| e.id == "000001-manual").unwrap().order = 9;
    ui.frames(2);
    let (screen, parts) = saveload(&ui, root);
    assert_eq!(screen.selected(), Some(&entry("000001-manual")));
    assert_eq!(ui.focus(), parts.row(&entry("000001-manual")));
    // Its row is the second now: one up is New, one down the next newest.
    ui.tap(GamepadButton::DPadDown);
    assert_eq!(saveload(&ui, root).0.selected(), Some(&entry("000007-quick")));
}

#[test]
fn saveload_delete_needs_confirmation_and_esc_backs_out() {
    let mut ui = saves_ui();
    let root = open_saveload(&mut ui, saves(SaveLoadMode::Load));
    // Context1 (pad West) asks; Esc cancels the question, not the screen.
    ui.tap(GamepadButton::West);
    assert_eq!(
        saveload(&ui, root).0.pending(),
        Some(&SaveLoadChoice::Delete("000007-quick".into()))
    );
    tap_key(&mut ui, KeyCode::Escape);
    assert_eq!(saveload(&ui, root).0.pending(), None);
    assert!(take_choices(&mut ui).is_empty());
    assert!(
        ui.world()
            .resource::<ScreenStackRes>()
            .0
            .is_open("saveload")
    );

    // The delete button asks too; "yes" deletes.
    let [_, delete] = saveload(&ui, root).1.buttons();
    ui.world_mut().trigger(Activate { entity: delete });
    ui.frames(1);
    assert!(
        take_choices(&mut ui).is_empty(),
        "nothing without confirming"
    );
    let [yes, _] = saveload(&ui, root).1.confirm_buttons();
    ui.world_mut().trigger(Activate { entity: yes });
    ui.frames(1);
    assert_eq!(
        take_choices(&mut ui),
        vec![SaveLoadChoice::Delete("000007-quick".into())]
    );

    // Without permission to delete, nothing asks.
    ui.world_mut()
        .get_mut::<SaveLoadScreen>(root)
        .unwrap()
        .model
        .can_delete = false;
    ui.frames(1);
    ui.tap(GamepadButton::West);
    assert_eq!(saveload(&ui, root).0.pending(), None);
    assert!(ui.class_of(delete).contains("disabled"));

    // Esc: back, and the screen closes.
    tap_key(&mut ui, KeyCode::Escape);
    assert_eq!(take_choices(&mut ui), vec![SaveLoadChoice::Back]);
    assert!(
        !ui.world()
            .resource::<ScreenStackRes>()
            .0
            .is_open("saveload")
    );
}

// ---------------------------------------------------------------- pause menu

#[derive(Resource, Default)]
struct PauseChoices(Vec<PauseChoice>);

fn collect_pause(mut events: MessageReader<PauseMenuEvent>, mut out: ResMut<PauseChoices>) {
    out.0.extend(events.read().map(|e| e.choice));
}

fn open_pause(model: PauseMenuModel) -> (Ui, Entity) {
    let mut ui = Ui::with(|app| {
        app.init_resource::<PauseChoices>()
            .add_systems(Update, collect_pause.after(ScreenSystems::Sync));
    });
    let root = ui.open("pause", PauseMenuScreen::new(model));
    ui.frames(2);
    (ui, root)
}

fn pause_parts(ui: &Ui, root: Entity) -> &PauseMenuParts {
    ui.world().get::<PauseMenuParts>(root).unwrap()
}

fn take_pause(ui: &mut Ui) -> Vec<PauseChoice> {
    std::mem::take(&mut ui.world_mut().resource_mut::<PauseChoices>().0)
}

fn pause_open(ui: &Ui) -> bool {
    ui.world().resource::<ScreenStackRes>().0.is_open("pause")
}

#[test]
fn pause_menu_opens_on_resume_and_skips_disabled_entries() {
    let mut model = PauseMenuModel::default();
    model.set_enabled(PauseChoice::Save, false);
    let (mut ui, root) = open_pause(model);
    let parts = pause_parts(&ui, root);
    assert_eq!(parts.order(), PauseChoice::ALL.as_slice());
    let entries = PauseChoice::ALL.map(|c| parts.entry(c).unwrap());
    let texts = entries.map(|e| ui.text_of(e));
    assert_eq!(
        texts,
        [
            "Resume",
            "Save game",
            "Load game",
            "Options",
            "Main menu",
            "Quit"
        ]
    );
    assert_eq!(ui.focus(), Some(entries[0]), "focus starts on Resume");
    assert!(ui.class_of(entries[1]).contains("disabled"));
    assert!(!ui.class_of(entries[2]).contains("disabled"));
    assert!(ui.class_of(entries[4]).contains("main-menu"));
    assert!(ui.class_of(entries[5]).contains("quit"));
    assert!(
        ui.world().resource::<ScreenStackRes>().0.pauses_game(),
        "the record pauses the game while open"
    );

    // Down skips the disabled Save; up skips it back.
    ui.tap(GamepadButton::DPadDown);
    assert_eq!(ui.focus(), Some(entries[2]));
    ui.tap(GamepadButton::DPadUp);
    assert_eq!(ui.focus(), Some(entries[0]));
    // A click on the disabled entry does nothing.
    ui.world_mut().trigger(Activate { entity: entries[1] });
    ui.frames(1);
    assert!(take_pause(&mut ui).is_empty());

    // Enabled again by the app: the class goes, the same entity stays.
    ui.world_mut()
        .get_mut::<PauseMenuScreen>(root)
        .unwrap()
        .model
        .set_enabled(PauseChoice::Save, true);
    ui.frames(1);
    assert_eq!(
        pause_parts(&ui, root).entry(PauseChoice::Save),
        Some(entries[1])
    );
    assert!(!ui.class_of(entries[1]).contains("disabled"));
    ui.tap(GamepadButton::DPadDown);
    assert_eq!(ui.focus(), Some(entries[1]));
}

/// The windows without a key stand apart under the entries: down goes on to them, they leave and come back with the model,
/// and one that changes its group is drawn in the other.
#[test]
fn pause_menu_lists_windows_without_a_key_aside() {
    let aside = |choices: &[PauseChoice]| choices.iter().copied().map(PauseEntry::new).collect::<Vec<_>>();
    let shown = |ui: &mut Ui| {
        let mut lists = ui.world_mut().query::<(&Name, &Node)>();
        lists.iter(ui.world()).find(|(n, _)| n.as_str() == "sf-pause-aside").expect("the list").1.display != Display::None
    };
    let (mut ui, root) = open_pause(PauseMenuModel::default());
    assert!(!shown(&mut ui), "nothing aside, no gap for it");
    let set = |ui: &mut Ui, choices: &[PauseChoice]| {
        ui.world_mut().get_mut::<PauseMenuScreen>(root).unwrap().model.aside = aside(choices);
        ui.frames(1);
    };
    set(&mut ui, &[PauseChoice::Journal, PauseChoice::Rest]);
    assert!(shown(&mut ui));
    let rest = pause_parts(&ui, root).entry(PauseChoice::Rest).unwrap();
    assert!(ui.class_of(rest).contains("aside"));
    for _ in 0..=PauseChoice::ALL.len() {
        ui.tap(GamepadButton::DPadDown);
    }
    assert_eq!(ui.focus(), Some(rest));
    ui.tap(GamepadButton::South);
    assert_eq!(take_pause(&mut ui), vec![PauseChoice::Rest]);

    // The one with the focus goes: the focus is back on Resume.
    set(&mut ui, &[]);
    assert!(!shown(&mut ui) && pause_parts(&ui, root).entry(PauseChoice::Rest).is_none());
    assert_eq!(ui.focus(), pause_parts(&ui, root).entry(PauseChoice::Resume));
    ui.world_mut().get_mut::<PauseMenuScreen>(root).unwrap().model.entries.push(PauseEntry::new(PauseChoice::Rest));
    ui.frames(1);
    let rest = pause_parts(&ui, root).entry(PauseChoice::Rest).unwrap();
    assert_eq!((ui.text_of(rest).as_str(), ui.class_of(rest).contains("aside")), ("Rest or wait", false));
}

#[test]
fn pause_menu_sends_choices_and_back_resumes() {
    let (mut ui, _) = open_pause(PauseMenuModel::default());
    for expected in [PauseChoice::Save, PauseChoice::Load, PauseChoice::Options] {
        ui.tap(GamepadButton::DPadDown);
        ui.tap(GamepadButton::South);
        assert_eq!(take_pause(&mut ui), vec![expected]);
        assert!(pause_open(&ui), "the app decides what {expected:?} does");
    }
    // Back (pad East): resume, and the screen closes.
    ui.tap(GamepadButton::East);
    assert_eq!(take_pause(&mut ui), vec![PauseChoice::Resume]);
    assert!(!pause_open(&ui));

    // Resume chosen: the same.
    let (mut ui, _) = open_pause(PauseMenuModel::default());
    ui.tap(GamepadButton::South);
    assert_eq!(take_pause(&mut ui), vec![PauseChoice::Resume]);
    assert!(!pause_open(&ui));
}

// ---------------------------------------------------------------- death screen

#[derive(Resource, Default)]
struct DeathChoices(Vec<DeathChoice>);

fn collect_death(mut events: MessageReader<DeathScreenEvent>, mut out: ResMut<DeathChoices>) {
    out.0.extend(events.read().map(|e| e.choice));
}

fn take_death(ui: &mut Ui) -> Vec<DeathChoice> {
    std::mem::take(&mut ui.world_mut().resource_mut::<DeathChoices>().0)
}

fn death_model(ui: &mut Ui, root: Entity) -> Mut<'_, DeathScreenModel> {
    ui.world_mut()
        .get_mut::<DeathScreen>(root)
        .unwrap()
        .map_unchanged(|s| &mut s.model)
}

/// The backdrop fades in with nothing to press; at full cover the window shows its entries
/// (Load most recent save only with a save, naming it), focus on the first; confirm sends the
/// choice and keeps the screen; Back and time do nothing.
#[test]
fn death_screen_fades_in_then_offers_its_entries_and_never_closes_itself() {
    let mut ui = Ui::with(|app| {
        app.init_resource::<DeathChoices>()
            .add_systems(Update, collect_death.after(ScreenSystems::Sync));
    });
    let root = ui.open("death", DeathScreen::new(DeathScreenModel::default()));
    let parts = ui.world().get::<DeathScreenParts>(root).unwrap();
    let window = parts.window();
    assert_eq!(parts.order(), [DeathChoice::ChooseSave, DeathChoice::MainMenu], "no save");
    let display = |ui: &Ui| ui.world().get::<Node>(window).unwrap().display;
    let alpha = |ui: &Ui| ui.world().get::<BackgroundColor>(root).unwrap().0.alpha();
    assert_eq!(display(&ui), Display::None);
    assert!(alpha(&ui) <= 0.0);
    assert_eq!(ui.focus(), None);
    ui.tap(GamepadButton::South);
    assert!(take_death(&mut ui).is_empty(), "nothing takes input in the fade");

    death_model(&mut ui, root).fade = 0.5;
    ui.frames(1);
    assert!(alpha(&ui) > 0.0 && display(&ui) == Display::None);
    *death_model(&mut ui, root) = DeathScreenModel {
        recent: Some("Quicksave, day 3".into()),
        fade: 1.0,
        ..DeathScreenModel::default()
    };
    ui.frames(2);
    assert_eq!(display(&ui), Display::Flex);
    let parts = ui.world().get::<DeathScreenParts>(root).unwrap();
    assert_eq!(parts.order(), [DeathChoice::LoadRecent, DeathChoice::ChooseSave, DeathChoice::MainMenu]);
    let entries = parts.order().iter().map(|c| parts.entry(*c).unwrap()).collect::<Vec<_>>();
    let recent = parts.recent();
    let texts: Vec<String> = entries.iter().map(|e| ui.text_of(*e)).collect();
    assert_eq!(texts, ["Load last save", "Choose a save", "Main menu"]);
    assert_eq!(ui.text_of(recent), "Quicksave, day 3");
    assert_eq!(ui.focus(), Some(entries[0]));

    ui.tap(GamepadButton::South);
    assert_eq!(take_death(&mut ui), [DeathChoice::LoadRecent]);
    ui.tap(GamepadButton::DPadDown);
    ui.tap(GamepadButton::South);
    assert_eq!(take_death(&mut ui), [DeathChoice::ChooseSave]);
    ui.world_mut().trigger(Activate { entity: entries[2] });
    ui.frames(1);
    assert_eq!(take_death(&mut ui), [DeathChoice::MainMenu]);
    ui.tap(GamepadButton::East);
    ui.frames(600);
    let open = ui.world().resource::<ScreenStackRes>().0.is_open("death");
    assert!(open, "no Back, no timeout (XAG 116)");
    assert!(take_death(&mut ui).is_empty());
}

/// A game where the dead return offers that instead of what needs saves.
#[test]
fn death_screen_offers_what_the_app_says() {
    let mut ui = Ui::with(|app| {
        app.init_resource::<DeathChoices>()
            .add_systems(Update, collect_death.after(ScreenSystems::Sync));
    });
    let model = DeathScreenModel { fade: 1.0, offers: vec![DeathChoice::Respawn], ..DeathScreenModel::default() };
    let root = ui.open("death", DeathScreen::new(model));
    ui.frames(2);
    let parts = ui.world().get::<DeathScreenParts>(root).unwrap();
    assert_eq!(parts.order(), [DeathChoice::Respawn]);
    let entry = parts.entry(DeathChoice::Respawn).unwrap();
    assert_eq!((ui.text_of(entry).as_str(), ui.focus()), ("Respawn", Some(entry)));
    ui.tap(GamepadButton::South);
    assert_eq!(take_death(&mut ui), [DeathChoice::Respawn]);
}

/// The demo screens plus a modal dialog.
fn registry_with_modal() -> sf_ui::UiRegistry {
    const MODAL: &str = r#"
[[define]]
kind = "ui.screen"
id = "confirm"
value = { layer = "Modal", input = "modal", implementation = { Template = "confirm" } }
"#;
    let mut db = sf_records::RecordDb::new();
    sf_ui::register_kinds(&mut db).unwrap();
    let base = db.add_source("demo", &[]);
    for text in [demo::SCREENS, demo::SETTINGS, MODAL] {
        let outcome =
            sf_records::apply_record_file(&mut db, base, text, sf_records::RecordFormat::Toml)
                .unwrap();
        assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    }
    sf_ui::UiRegistry::build(&db).0
}

/// Only the input target takes clicks (menus.md §7): with pause under options and a modal over
/// options, activating a pause entry or an options tab does nothing; with the modal closed the
/// options tab works; options' own Back pops it and pause shows in that same frame, then takes
/// clicks.
#[test]
fn only_the_input_target_takes_clicks() {
    let mut ui = Ui::with(|app| {
        app.insert_resource(UiRegistryRes(registry_with_modal()))
            .init_resource::<PauseChoices>()
            .init_resource::<OptionChanges>()
            .add_systems(
                Update,
                (collect_pause, collect_options).after(ScreenSystems::Sync),
            );
    });
    let pause = ui.open("pause", PauseMenuScreen::new(PauseMenuModel::default()));
    let model = OptionsModel::from_settings(&demo::registry(), None, None);
    let options = ui.open("options", OptionsScreen::new(model));
    let dialog = ui.open("confirm", Node::default());
    let save = pause_parts(&ui, pause).entry(PauseChoice::Save).unwrap();
    let tab = options_parts(&ui, options).tab(1).unwrap();
    let page = |ui: &Ui| ui.world().get::<OptionsScreen>(options).unwrap().page();
    let shown = |ui: &Ui, e: Entity| ui.world().get::<Visibility>(e) != Some(&Visibility::Hidden);
    assert!(!shown(&ui, pause), "options covers pause");
    assert!(shown(&ui, options), "a modal leaves options drawn");

    ui.world_mut().trigger(Activate { entity: save });
    ui.world_mut().trigger(Activate { entity: tab });
    ui.frames(2);
    assert!(take_pause(&mut ui).is_empty(), "pause is not the target");
    assert_eq!(page(&ui), 0, "options is under the modal");

    ui.world_mut().despawn(dialog);
    ui.world_mut()
        .resource_mut::<ScreenStackRes>()
        .0
        .close("confirm");
    ui.frames(2);
    ui.world_mut().trigger(Activate { entity: tab });
    ui.frames(1);
    assert_eq!(page(&ui), 1, "options is the target again");
    ui.world_mut().trigger(Activate { entity: save });
    ui.frames(1);
    assert!(take_pause(&mut ui).is_empty(), "pause is still covered");

    // Back (pad East), handled by the options screen itself: pause shows in the same update.
    ui.set_button(GamepadButton::East, true);
    ui.app.update();
    assert!(!ui.world().resource::<ScreenStackRes>().0.is_open("options"));
    assert!(shown(&ui, pause), "the uncovered screen shows the frame Back closes options");
    ui.set_button(GamepadButton::East, false);
    ui.frames(2);
    ui.world_mut().trigger(Activate { entity: save });
    ui.frames(1);
    assert_eq!(take_pause(&mut ui), vec![PauseChoice::Save]);
}

#[test]
fn pause_menu_quit_asks_first() {
    let (mut ui, root) = open_pause(PauseMenuModel::default());
    let parts = pause_parts(&ui, root);
    let quit = parts.entry(PauseChoice::Quit).unwrap();
    let [yes, no] = parts.confirm_buttons();
    let overlay = parts.overlay();
    for _ in 0..6 {
        ui.tap(GamepadButton::DPadDown);
    }
    assert_eq!(ui.focus(), Some(quit));
    let asking = |ui: &Ui| {
        ui.world()
            .get::<PauseMenuScreen>(root)
            .unwrap()
            .asking_quit()
    };

    // Quit asks, No focused; No returns to the menu.
    ui.tap(GamepadButton::South);
    assert!(take_pause(&mut ui).is_empty());
    assert!(asking(&ui));
    assert_eq!(ui.focus(), Some(no));
    assert_eq!(
        ui.world().get::<Node>(overlay).unwrap().display,
        Display::Flex
    );
    assert!(ui.text_of(overlay).contains("Quit the game?"));
    ui.tap(GamepadButton::South);
    assert!(take_pause(&mut ui).is_empty());
    assert!(!asking(&ui));
    assert_eq!(ui.focus(), Some(quit), "back on Quit");
    assert_eq!(
        ui.world().get::<Node>(overlay).unwrap().display,
        Display::None
    );

    // Esc answers no too, and the menu stays.
    ui.tap(GamepadButton::South);
    assert!(asking(&ui));
    tap_key(&mut ui, KeyCode::Escape);
    assert!(!asking(&ui));
    assert!(take_pause(&mut ui).is_empty());
    assert!(pause_open(&ui));
    assert_eq!(ui.focus(), Some(quit));

    // Yes quits.
    ui.tap(GamepadButton::South);
    ui.tap(GamepadButton::DPadLeft);
    assert_eq!(ui.focus(), Some(yes));
    ui.tap(GamepadButton::South);
    assert_eq!(take_pause(&mut ui), vec![PauseChoice::Quit]);
    assert!(!asking(&ui));
}

#[test]
fn pause_menu_main_menu_asks_first() {
    let (mut ui, root) = open_pause(PauseMenuModel::default());
    let parts = pause_parts(&ui, root);
    let main_menu = parts.entry(PauseChoice::MainMenu).unwrap();
    let [yes, no] = parts.confirm_buttons();
    let overlay = parts.overlay();
    for _ in 0..4 {
        ui.tap(GamepadButton::DPadDown);
    }
    assert_eq!(ui.focus(), Some(main_menu));
    let asking = |ui: &Ui| ui.world().get::<PauseMenuScreen>(root).unwrap().asking();

    // Main menu asks its own question, No focused; No returns focus to Main menu.
    ui.tap(GamepadButton::South);
    assert!(take_pause(&mut ui).is_empty());
    assert_eq!(asking(&ui), Some(PauseChoice::MainMenu));
    assert_eq!(ui.focus(), Some(no));
    assert_eq!(
        ui.world().get::<Node>(overlay).unwrap().display,
        Display::Flex
    );
    let text = ui.text_of(overlay);
    assert!(
        text.contains("Return to the main menu? Unsaved progress will be lost.")
            && !text.contains("Quit the game?"),
        "{text}"
    );
    ui.tap(GamepadButton::South);
    assert!(take_pause(&mut ui).is_empty());
    assert_eq!(asking(&ui), None);
    assert_eq!(ui.focus(), Some(main_menu), "back on Main menu");
    assert_eq!(
        ui.world().get::<Node>(overlay).unwrap().display,
        Display::None
    );

    // Esc answers no too.
    ui.tap(GamepadButton::South);
    tap_key(&mut ui, KeyCode::Escape);
    assert_eq!(asking(&ui), None);
    assert!(take_pause(&mut ui).is_empty());
    assert!(pause_open(&ui));
    assert_eq!(ui.focus(), Some(main_menu));

    // Yes sends Main menu (the app leaves; the screen stays until it does).
    ui.tap(GamepadButton::South);
    ui.tap(GamepadButton::DPadLeft);
    assert_eq!(ui.focus(), Some(yes));
    ui.tap(GamepadButton::South);
    assert_eq!(take_pause(&mut ui), vec![PauseChoice::MainMenu]);
    assert_eq!(asking(&ui), None);
    assert!(pause_open(&ui));
}

// ---------------------------------------------------------------- main menu

#[derive(Resource, Default)]
struct MainMenuChoices(Vec<String>);

fn collect_main_menu(mut events: MessageReader<MainMenuEvent>, mut out: ResMut<MainMenuChoices>) {
    out.0.extend(events.read().map(|e| e.id.clone()));
}

fn open_main_menu(model: MainMenuModel) -> (Ui, Entity) {
    open_main_menu_as(sf_ui::MainMenuLook::default(), model)
}

fn open_main_menu_as(look: sf_ui::MainMenuLook, model: MainMenuModel) -> (Ui, Entity) {
    let mut ui = Ui::with(|app| {
        app.init_resource::<MainMenuChoices>()
            .add_systems(Update, collect_main_menu.after(ScreenSystems::Sync));
    });
    let root = ui.open("main_menu", MainMenuScreen::new(model).with_look(look));
    ui.frames(2);
    (ui, root)
}

fn main_menu_parts(ui: &Ui, root: Entity) -> &MainMenuParts {
    ui.world().get::<MainMenuParts>(root).unwrap()
}

fn take_main_menu(ui: &mut Ui) -> Vec<String> {
    std::mem::take(&mut ui.world_mut().resource_mut::<MainMenuChoices>().0)
}

fn main_menu_open(ui: &Ui) -> bool {
    ui.world()
        .resource::<ScreenStackRes>()
        .0
        .is_open("main_menu")
}

const MAIN_IDS: [&str; 6] = ["continue", "new", "load", "options", "credits", "quit"];

#[test]
fn main_menu_lists_app_entries_in_order_and_skips_disabled() {
    let (mut ui, root) = open_main_menu(demo::main_menu());
    let parts = main_menu_parts(&ui, root);
    assert_eq!(parts.order(), MAIN_IDS.map(String::from).as_slice());
    let entries = MAIN_IDS.map(|id| parts.entry(id).unwrap());
    let texts = entries.map(|e| ui.text_of(e));
    let labels = [
        "Continue",
        "New game",
        "Load game",
        "Options",
        "Credits",
        "Quit",
    ];
    assert_eq!(texts, labels);
    let title = parts.title();
    let images = [parts.title_image(), parts.background()];
    assert_eq!(ui.text_of(title), "Demo Game");
    let display = |ui: &Ui, e: Entity| ui.world().get::<Node>(e).unwrap().display;
    assert_eq!(display(&ui, title), Display::Flex);
    for image in images {
        assert_eq!(display(&ui, image), Display::None, "no logo or background");
    }
    assert!(ui.class_of(entries[0]).contains("disabled"));
    assert!(ui.class_of(entries[5]).contains("quit"));
    assert_eq!(
        ui.focus(),
        Some(entries[1]),
        "focus starts on the first enabled entry"
    );
    assert!(!ui.world().resource::<ScreenStackRes>().0.pauses_game());

    // Up is clamped (Continue is disabled); down to the end and clamped there.
    ui.tap(GamepadButton::DPadUp);
    assert_eq!(ui.focus(), Some(entries[1]));
    for _ in 0..6 {
        ui.tap(GamepadButton::DPadDown);
    }
    assert_eq!(ui.focus(), Some(entries[5]));
    // A click on the disabled entry does nothing.
    ui.world_mut().trigger(Activate { entity: entries[0] });
    ui.frames(1);
    assert!(take_main_menu(&mut ui).is_empty());

    // Enabled and relabelled by the app: same entity, new text, the class goes.
    {
        let world = ui.world_mut();
        let mut screen = world.get_mut::<MainMenuScreen>(root).unwrap();
        screen.model.set_enabled("continue", true);
        screen.model.entries[0].label = "Continue (day 3)".into();
    }
    ui.frames(1);
    let entry = main_menu_parts(&ui, root).entry("continue");
    assert_eq!(entry, Some(entries[0]));
    assert!(!ui.class_of(entries[0]).contains("disabled"));
    assert_eq!(ui.text_of(entries[0]), "Continue (day 3)");
    for _ in 0..6 {
        ui.tap(GamepadButton::DPadUp);
    }
    assert_eq!(ui.focus(), Some(entries[0]));

    // A logo from the app: the slot shows it.
    ui.world_mut()
        .get_mut::<MainMenuScreen>(root)
        .unwrap()
        .model
        .title_image = Some(Handle::default());
    ui.frames(1);
    assert_eq!(display(&ui, images[0]), Display::Flex);
    assert!(ui.world().get::<ImageNode>(images[0]).is_some());
    assert_eq!(display(&ui, images[1]), Display::None);
}

#[test]
fn main_menu_sends_ids_and_ignores_back() {
    let (mut ui, _) = open_main_menu(demo::main_menu());
    // Confirm on the first enabled entry, then each one below (Quit aside).
    ui.tap(GamepadButton::South);
    assert_eq!(take_main_menu(&mut ui), vec!["new".to_owned()]);
    for expected in ["load", "options", "credits"] {
        ui.tap(GamepadButton::DPadDown);
        ui.tap(GamepadButton::South);
        assert_eq!(take_main_menu(&mut ui), vec![expected.to_owned()]);
        assert!(main_menu_open(&ui), "the app decides what {expected} does");
    }
    // Back (pad East, Esc): the top level, nothing happens.
    ui.tap(GamepadButton::East);
    tap_key(&mut ui, KeyCode::Escape);
    assert!(take_main_menu(&mut ui).is_empty());
    assert!(main_menu_open(&ui));

    // A back entry named by the model: Back chooses it.
    let (mut ui, _) = open_main_menu(demo::main_menu().with_back("credits"));
    ui.tap(GamepadButton::East);
    assert_eq!(take_main_menu(&mut ui), vec!["credits".to_owned()]);
    assert!(main_menu_open(&ui));
}

#[test]
fn main_menu_quit_asks_first() {
    let (mut ui, root) = open_main_menu(demo::main_menu().with_back("quit"));
    let parts = main_menu_parts(&ui, root);
    let quit = parts.entry("quit").unwrap();
    let [yes, no] = parts.confirm_buttons();
    let overlay = parts.overlay();
    for _ in 0..4 {
        ui.tap(GamepadButton::DPadDown);
    }
    assert_eq!(ui.focus(), Some(quit));
    let asking = |ui: &Ui| {
        ui.world()
            .get::<MainMenuScreen>(root)
            .unwrap()
            .asking_quit()
    };

    // Quit asks, No focused; No returns to the menu.
    ui.tap(GamepadButton::South);
    assert!(take_main_menu(&mut ui).is_empty());
    assert!(asking(&ui));
    assert_eq!(ui.focus(), Some(no));
    assert_eq!(
        ui.world().get::<Node>(overlay).unwrap().display,
        Display::Flex
    );
    assert!(ui.text_of(overlay).contains("Quit the game?"));
    ui.tap(GamepadButton::South);
    assert!(take_main_menu(&mut ui).is_empty());
    assert!(!asking(&ui));
    assert_eq!(ui.focus(), Some(quit), "back on Quit");

    // Esc (the back entry is Quit) asks; Esc again answers no.
    tap_key(&mut ui, KeyCode::Escape);
    assert!(asking(&ui));
    tap_key(&mut ui, KeyCode::Escape);
    assert!(!asking(&ui));
    assert!(take_main_menu(&mut ui).is_empty());
    assert_eq!(ui.focus(), Some(quit));

    // Yes sends the quit id; the screen stays for the app to close.
    ui.tap(GamepadButton::South);
    ui.tap(GamepadButton::DPadLeft);
    assert_eq!(ui.focus(), Some(yes));
    ui.tap(GamepadButton::South);
    assert_eq!(take_main_menu(&mut ui), vec!["quit".to_owned()]);
    assert!(!asking(&ui));
    assert!(main_menu_open(&ui));
    assert_eq!(
        ui.world().get::<Node>(overlay).unwrap().display,
        Display::None
    );
}

// ---------------------------------------------------------------- options

#[derive(Resource, Default)]
struct OptionChanges(Vec<OptionsChange>);

fn collect_options(mut events: MessageReader<OptionsEvent>, mut out: ResMut<OptionChanges>) {
    out.0.extend(events.read().map(|e| e.change.clone()));
}

/// The container screen: its panel, its footer, nothing moving.
#[path = "tests_loot.rs"]
mod loot;

/// What closed screens cost.
#[path = "tests_idle.rs"]
mod idle;

/// The options screen's description pane.
#[path = "tests_options_pane.rs"]
mod options_pane;

/// Options rows' record conditions, order and format.
#[path = "tests_options_conditions.rs"]
mod options_conditions;

/// The options footer: Reset page (asks first) and Back.
#[path = "tests_options_footer.rs"]
mod options_footer;

/// Staged options rows: Apply, Revert, the keep-or-revert countdown.
#[path = "tests_options_apply.rs"]
mod options_apply;

/// Rows that do something and hold no value.
#[path = "tests_options_action.rs"]
mod options_action;

#[path = "tests_stock_words.rs"]
mod stock_words;

/// A preset driver's choice (levels plus `custom`): steps cycle the levels and skip `custom`,
/// wrapping; from `custom` right goes to the first level, left to the last; a choice of only
/// `custom` doesn't step.
#[test]
fn choice_steps_skip_the_derived_custom_level() {
    use sf_ui::SettingValue::Text;
    let options = ["low", "high", "custom"].map(|o| (o.to_owned(), o.to_owned()));
    let row = |value: &str| OptionRow {
        key: "sg.shadows".into(),
        label: "Shadows".into(),
        kind: OptionKind::Choice(options.to_vec()),
        value: Text(value.into()),
        in_force: None,
        enabled: true,
        description: None,
        disabled_reason: None,
        restart: false,
        default: Text("high".into()),
        format: sf_ui::records::ValueFormat::Raw,
        reset: true,
    };
    assert_eq!(row("low").stepped(1), Some(Text("high".into())));
    assert_eq!(row("high").stepped(1), Some(Text("low".into())), "wraps over custom");
    assert_eq!(row("low").stepped(-1), Some(Text("high".into())), "wraps back over custom");
    assert_eq!(row("custom").stepped(1), Some(Text("low".into())));
    assert_eq!(row("custom").stepped(-1), Some(Text("high".into())));
    assert_eq!(row("gone").stepped(-1), Some(Text("low".into())), "an unknown value goes to the first");
    let only = OptionRow { kind: OptionKind::Choice(vec![("custom".into(), "Custom".into())]), ..row("custom") };
    assert_eq!(only.stepped(1), None);
}

/// Role classes on the stock screens' windows, boxes and framed buttons.
#[path = "tests_roles.rs"]
mod roles;

fn open_options() -> (Ui, Entity) {
    open_options_with(OptionsModel::from_settings(&demo::registry(), None, None))
}

fn open_options_with(model: OptionsModel) -> (Ui, Entity) {
    let mut ui = Ui::with(|app| {
        app.init_resource::<OptionChanges>()
            .add_systems(Update, collect_options.after(ScreenSystems::Sync));
    });
    let root = ui.open("options", OptionsScreen::new(model));
    ui.frames(2);
    (ui, root)
}

fn options_parts(ui: &Ui, root: Entity) -> &OptionsParts {
    ui.world().get::<OptionsParts>(root).unwrap()
}

fn take_options(ui: &mut Ui) -> Vec<OptionsChange> {
    std::mem::take(&mut ui.world_mut().resource_mut::<OptionChanges>().0)
}

fn options_open(ui: &Ui) -> bool {
    ui.world().resource::<ScreenStackRes>().0.is_open("options")
}

fn option_value(ui: &Ui, root: Entity, key: &str) -> String {
    ui.text_of(options_parts(ui, root).value(key).unwrap())
}

fn set(key: &str, value: sf_ui::SettingValue) -> OptionsChange {
    OptionsChange::Set(key.into(), value)
}

#[test]
fn options_builds_pages_from_records_and_tabs_switch_pages() {
    let (mut ui, root) = open_options();
    let screen = ui.world().get::<OptionsScreen>(root).unwrap();
    let pages: Vec<(&str, &str)> = screen
        .model
        .pages
        .iter()
        .map(|p| (p.id.as_str(), p.label.as_str()))
        .collect();
    assert_eq!(
        pages,
        [
            ("audio", "Audio"),
            ("interface", "Interface"),
            ("controls", "Controls"),
            ("gameplay", "Gameplay"),
            ("display", "Display")
        ],
        "built-ins first, then the records in order"
    );
    let parts = options_parts(&ui, root);
    let keys = parts.row_keys();
    assert_eq!(keys.len(), sf_ui::AUDIO_BUSES.len(), "a volume each, no mute");
    assert_eq!(keys[0], sf_ui::audio_volume_key("master"));
    let first = parts.row(&keys[0]).unwrap();
    let tabs = [0, 1, 3, 4].map(|i| parts.tab(i).unwrap());
    assert_eq!(ui.focus(), Some(first), "focus starts on the first row");
    assert!(ui.text_of(first).starts_with("Audio master volume"));
    assert_eq!(option_value(&ui, root, &keys[0]), "100%");
    assert!(ui.class_of(first).contains("slider"));
    assert_eq!(ui.text_of(tabs[2]), "Gameplay");
    assert!(ui.class_of(tabs[0]).contains("selected"));

    // Tab next (right trigger): the built-in interface page (the intro videos choice).
    ui.tap(GamepadButton::RightTrigger);
    assert_eq!(
        options_parts(&ui, root).row_keys(),
        [sf_ui::INTRO_VIDEOS_KEY]
    );
    // Again: the built-in controls page, whose row opens the key bindings.
    ui.tap(GamepadButton::RightTrigger);
    assert_eq!(options_parts(&ui, root).row_keys(), [sf_ui::KEYBINDS_KEY]);
    ui.tap(GamepadButton::South);
    assert_eq!(take_options(&mut ui), [OptionsChange::OpenKeybinds]);
    // Again: the gameplay page, focus on its first row.
    ui.tap(GamepadButton::RightTrigger);
    let parts = options_parts(&ui, root);
    assert_eq!(parts.row_keys(), ["demo.difficulty", "demo.subtitles"]);
    let difficulty = parts.row("demo.difficulty").unwrap();
    let subtitles = parts.row("demo.subtitles").unwrap();
    assert_eq!(ui.focus(), Some(difficulty));
    assert!(ui.class_of(tabs[2]).contains("selected"));
    assert!(!ui.class_of(tabs[0]).contains("selected"));
    assert_eq!(option_value(&ui, root, "demo.difficulty"), "50");
    assert_eq!(option_value(&ui, root, "demo.subtitles"), "On");
    assert!(ui.class_of(subtitles).contains("toggle"));

    // A disabled row is skipped; down stays on the last one.
    ui.world_mut()
        .get_mut::<OptionsScreen>(root)
        .unwrap()
        .model
        .set_enabled("demo.subtitles", false);
    ui.frames(1);
    assert!(ui.class_of(subtitles).contains("disabled"));
    ui.tap(GamepadButton::DPadDown);
    assert_eq!(ui.focus(), Some(difficulty));

    // Tab prev four times wraps to the last page; a click on a tab switches too.
    for _ in 0..4 {
        ui.tap(GamepadButton::LeftTrigger);
    }
    assert_eq!(ui.world().get::<OptionsScreen>(root).unwrap().page(), 4);
    assert_eq!(
        options_parts(&ui, root).row_keys(),
        ["demo.quality", "demo.brightness"]
    );
    ui.world_mut().trigger(Activate { entity: tabs[0] });
    ui.frames(1);
    assert_eq!(ui.world().get::<OptionsScreen>(root).unwrap().page(), 0);
    assert!(take_options(&mut ui).is_empty(), "browsing changes nothing");
}

#[test]
fn options_left_right_step_values_within_bounds() {
    use sf_ui::SettingValue::{Bool, Float, Int, Text};
    let (mut ui, root) = open_options();
    // Past the built-in interface and controls pages to the gameplay page.
    ui.tap(GamepadButton::RightTrigger);
    ui.tap(GamepadButton::RightTrigger);
    ui.tap(GamepadButton::RightTrigger);

    // Int slider 0..=100 by 25, from 50.
    for _ in 0..3 {
        ui.tap(GamepadButton::DPadRight);
    }
    assert_eq!(
        take_options(&mut ui),
        [
            set("demo.difficulty", Int(75)),
            set("demo.difficulty", Int(100))
        ],
        "clamped at the maximum"
    );
    assert_eq!(option_value(&ui, root, "demo.difficulty"), "100");
    for _ in 0..5 {
        ui.tap(GamepadButton::DPadLeft);
    }
    assert_eq!(take_options(&mut ui).len(), 4, "100 down to 0, no further");
    assert_eq!(option_value(&ui, root, "demo.difficulty"), "0");
    // An arrow click steps once (the row is not activated with it).
    let [_, more] = options_parts(&ui, root).arrows("demo.difficulty").unwrap();
    ui.world_mut().trigger(Activate { entity: more });
    ui.frames(1);
    assert_eq!(take_options(&mut ui), [set("demo.difficulty", Int(25))]);

    // Toggle: left or right flips, and so does confirm.
    ui.tap(GamepadButton::DPadDown);
    ui.tap(GamepadButton::DPadRight);
    assert_eq!(option_value(&ui, root, "demo.subtitles"), "Off");
    ui.tap(GamepadButton::DPadLeft);
    ui.tap(GamepadButton::South);
    assert_eq!(
        take_options(&mut ui),
        [
            set("demo.subtitles", Bool(false)),
            set("demo.subtitles", Bool(true)),
            set("demo.subtitles", Bool(false)),
        ]
    );

    // Choice: cycles, wrapping both ways.
    ui.tap(GamepadButton::RightTrigger);
    ui.tap(GamepadButton::DPadRight);
    ui.tap(GamepadButton::DPadRight);
    ui.tap(GamepadButton::DPadLeft);
    assert_eq!(
        take_options(&mut ui),
        [
            set("demo.quality", Text("high".into())),
            set("demo.quality", Text("low".into())),
            set("demo.quality", Text("high".into())),
        ]
    );
    assert_eq!(option_value(&ui, root, "demo.quality"), "High");

    // Float slider 0.5..=1.5 by 0.25, from 1.0.
    ui.tap(GamepadButton::DPadDown);
    for _ in 0..3 {
        ui.tap(GamepadButton::DPadRight);
    }
    assert_eq!(
        take_options(&mut ui),
        [
            set("demo.brightness", Float(1.25)),
            set("demo.brightness", Float(1.5))
        ]
    );
    assert_eq!(option_value(&ui, root, "demo.brightness"), "1.50");
    // Confirm on a slider changes nothing.
    ui.tap(GamepadButton::South);
    assert!(take_options(&mut ui).is_empty());
}

fn slider_value(ui: &Ui, slider: Entity) -> bevy_ui_widgets::SliderValue {
    *ui.world().get::<bevy_ui_widgets::SliderValue>(slider).unwrap()
}

/// What the widget sends on a drag or a track click.
fn drag_slider(ui: &mut Ui, slider: Entity, value: f32) {
    ui.world_mut().trigger(bevy_ui_widgets::ValueChange {
        source: slider,
        value,
        is_final: false,
    });
    ui.frames(1);
}

/// Shows the page `id` (whatever built-in pages come before it).
fn show_options_page(ui: &mut Ui, root: Entity, id: &str) {
    let mut screen = ui.world_mut().get_mut::<OptionsScreen>(root).unwrap();
    let page = screen.model.pages.iter().position(|p| p.id == id).unwrap();
    screen.set_page(page);
    ui.frames(1);
}

#[test]
fn options_slider_drag_snaps_to_steps_and_steps_move_the_thumb() {
    use sf_ui::SettingValue::{Float, Int};
    let (mut ui, root) = open_options();
    show_options_page(&mut ui, root, "gameplay");
    let parts = options_parts(&ui, root);
    let slider = parts.slider("demo.difficulty").unwrap();
    let thumb = parts.thumb("demo.difficulty").unwrap();
    assert!(parts.checkbox("demo.difficulty").is_none());
    assert!(ui.world().get::<bevy_ui_widgets::Slider>(slider).is_some());
    assert!(ui.class_of(slider).contains("sf-options-slider"));
    assert_eq!(slider_value(&ui, slider), bevy_ui_widgets::SliderValue(50.0));
    let range = *ui
        .world()
        .get::<bevy_ui_widgets::SliderRange>(slider)
        .unwrap();
    assert_eq!((range.start(), range.end()), (0.0, 100.0));

    // A drag to 62 (int 0..=100 by 25): still 50, nothing sent, the thumb back on the grid.
    drag_slider(&mut ui, slider, 62.0);
    assert!(take_options(&mut ui).is_empty());
    assert_eq!(slider_value(&ui, slider), bevy_ui_widgets::SliderValue(50.0));
    // On to 70: 75, sent once, shown, thumb at 75 %.
    drag_slider(&mut ui, slider, 70.0);
    assert_eq!(take_options(&mut ui), [set("demo.difficulty", Int(75))]);
    assert_eq!(option_value(&ui, root, "demo.difficulty"), "75");
    assert_eq!(slider_value(&ui, slider), bevy_ui_widgets::SliderValue(75.0));
    assert_eq!(ui.world().get::<Node>(thumb).unwrap().left, Val::Percent(75.0));
    // The widget's own event (a pad or a console): clamped to the range.
    ui.world_mut().trigger(bevy_ui_widgets::SetSliderValue {
        entity: slider,
        change: bevy_ui_widgets::SliderValueChange::Absolute(1000.0),
    });
    ui.frames(1);
    assert_eq!(take_options(&mut ui), [set("demo.difficulty", Int(100))]);

    // Left steps the row and moves the slider with it.
    ui.tap(GamepadButton::DPadLeft);
    assert_eq!(take_options(&mut ui), [set("demo.difficulty", Int(75))]);
    assert_eq!(slider_value(&ui, slider), bevy_ui_widgets::SliderValue(75.0));
    assert_eq!(ui.world().get::<Node>(thumb).unwrap().left, Val::Percent(75.0));

    // Float 0.5..=1.5 by 0.25: a drag to 1.3 lands on 1.25.
    show_options_page(&mut ui, root, "display");
    let slider = options_parts(&ui, root).slider("demo.brightness").unwrap();
    drag_slider(&mut ui, slider, 1.3);
    assert_eq!(take_options(&mut ui), [set("demo.brightness", Float(1.25))]);
    assert_eq!(option_value(&ui, root, "demo.brightness"), "1.25");
    assert_eq!(slider_value(&ui, slider), bevy_ui_widgets::SliderValue(1.25));
    assert_eq!(
        ui.world().get::<OptionsScreen>(root).unwrap().focus(),
        &OptionsFocus::Row("demo.brightness".into()),
        "a drag focuses its row"
    );
}

#[test]
fn options_checkbox_click_and_confirm_flip_the_toggle() {
    use sf_ui::SettingValue::Bool;
    let (mut ui, root) = open_options();
    show_options_page(&mut ui, root, "gameplay");
    let parts = options_parts(&ui, root);
    let checkbox = parts.checkbox("demo.subtitles").unwrap();
    let row = parts.row("demo.subtitles").unwrap();
    assert!(parts.arrows("demo.subtitles").is_none(), "a toggle has no arrows");
    assert!(parts.slider("demo.subtitles").is_none());
    let checked = |ui: &Ui| ui.world().get::<bevy::ui::Checked>(checkbox).is_some();
    assert!(checked(&ui));
    assert!(ui.class_of(checkbox).contains("checked"));

    // A click (the widget's toggle): unchecked, sent, shown, the row focused.
    ui.world_mut()
        .trigger(bevy_ui_widgets::ToggleChecked { entity: checkbox });
    ui.frames(1);
    assert_eq!(take_options(&mut ui), [set("demo.subtitles", Bool(false))]);
    assert!(!checked(&ui));
    assert!(!ui.class_of(checkbox).contains("checked"));
    assert_eq!(option_value(&ui, root, "demo.subtitles"), "Off");
    assert_eq!(ui.focus(), Some(row));

    // Confirm and right flip it too, and the box follows.
    ui.tap(GamepadButton::South);
    assert_eq!(take_options(&mut ui), [set("demo.subtitles", Bool(true))]);
    assert!(checked(&ui));
    ui.tap(GamepadButton::DPadRight);
    assert_eq!(take_options(&mut ui), [set("demo.subtitles", Bool(false))]);
    assert!(!checked(&ui));
}

#[test]
fn options_disabled_rows_ignore_their_widgets() {
    let (mut ui, root) = open_options();
    show_options_page(&mut ui, root, "gameplay");
    {
        let mut screen = ui.world_mut().get_mut::<OptionsScreen>(root).unwrap();
        screen
            .model
            .set_enabled("demo.difficulty", false)
            .set_enabled("demo.subtitles", false);
    }
    ui.frames(1);
    let parts = options_parts(&ui, root);
    let slider = parts.slider("demo.difficulty").unwrap();
    let checkbox = parts.checkbox("demo.subtitles").unwrap();
    for widget in [slider, checkbox] {
        assert!(ui.world().get::<bevy_ui::InteractionDisabled>(widget).is_some());
    }

    drag_slider(&mut ui, slider, 100.0);
    ui.world_mut().trigger(bevy_ui_widgets::SetSliderValue {
        entity: slider,
        change: bevy_ui_widgets::SliderValueChange::Absolute(0.0),
    });
    ui.world_mut()
        .trigger(bevy_ui_widgets::ToggleChecked { entity: checkbox });
    ui.world_mut().trigger(bevy_ui_widgets::ValueChange {
        source: checkbox,
        value: false,
        is_final: true,
    });
    ui.frames(1);
    assert!(take_options(&mut ui).is_empty());
    assert_eq!(slider_value(&ui, slider), bevy_ui_widgets::SliderValue(50.0));
    assert_eq!(option_value(&ui, root, "demo.difficulty"), "50");
    assert_eq!(option_value(&ui, root, "demo.subtitles"), "On");
}

#[test]
fn options_open_keybinds_and_back_closes() {
    let (mut ui, root) = open_options();
    // Past the built-in interface page to the controls page: the key bindings are a row there.
    ui.tap(GamepadButton::RightTrigger);
    ui.tap(GamepadButton::RightTrigger);
    let keybinds = options_parts(&ui, root).row(sf_ui::KEYBINDS_KEY).unwrap();
    assert_eq!(ui.focus(), Some(keybinds));
    ui.tap(GamepadButton::South);
    assert_eq!(take_options(&mut ui), [OptionsChange::OpenKeybinds]);
    assert!(options_open(&ui), "the app opens the keybinds on top");

    // Back (pad East): sent, and the screen closes.
    ui.tap(GamepadButton::East);
    assert_eq!(take_options(&mut ui), [OptionsChange::Back]);
    assert!(!options_open(&ui));
}

// ---------------------------------------------------------------- HUD

#[test]
fn hud_bars_keyed_and_prompt_glyph_follows_the_device() {
    let mut ui = Ui::new();
    demo::register_gameplay(&mut ui.world_mut().resource_mut::<UiKeymap>().0);
    ui.world_mut().insert_resource(demo::hud());
    let root = ui.open("hud", HudScreen);
    // BG-128: the full-screen HUD root lets clicks through to UI under it.
    assert_eq!(ui.world().get::<Pickable>(root), Some(&Pickable::IGNORE));
    let parts = ui.world().get::<HudParts>(root).unwrap();
    let health = parts.bar("health").unwrap();
    let glyph = parts.prompt_glyph();
    assert_eq!(ui.text_of(glyph), "E");
    assert!(
        ui.text_of(ui.world().get::<HudParts>(root).unwrap().prompt())
            .contains("Open Door")
    );

    // New values: the same bar entities; the fill follows.
    let mut view = demo::hud();
    view.bars[0].current = 20.0;
    view.bars.remove(1);
    ui.world_mut().insert_resource(view);
    ui.frames(2);
    let parts = ui.world().get::<HudParts>(root).unwrap();
    assert_eq!(parts.bar("health"), Some(health));
    assert!(parts.bar("magicka").is_none());
    let bar = ui.world().get::<Children>(health).unwrap()[1];
    assert!(ui.class_of(bar).contains("low"), "{}", ui.class_of(bar));
    let fill = ui.world().get::<Children>(bar).unwrap()[0];
    assert_eq!(
        ui.world().get::<Node>(fill).unwrap().width,
        Val::Percent(20.0)
    );

    // A pad press: the prompt shows the pad glyph (X on an Xbox pad for West).
    ui.tap(GamepadButton::DPadLeft);
    assert_eq!(ui.text_of(glyph), "X");
    // Not ready: greyed class.
    let mut view = ui.world().resource::<HudView>().clone();
    view.prompt.as_mut().unwrap().ready = false;
    ui.world_mut().insert_resource(view);
    ui.frames(1);
    let prompt = ui.world().get::<HudParts>(root).unwrap().prompt();
    assert!(ui.class_of(prompt).contains("blocked"));
    assert_eq!(hud::heading_label(48.0), "NE");
    assert_eq!(hud::heading_label(-90.0), "W");
}

/// The reticle: hidden, then a ring round the exact middle that closes in with the draw and says full; gone again.
#[test]
fn the_reticle_closes_in_with_the_draw_and_shows_full() {
    let mut ui = Ui::new();
    let root = ui.open("hud", HudScreen);
    ui.world_mut().insert_resource(demo::hud());
    ui.frames(2);
    let [area, ring] = ui.world().get::<HudParts>(root).unwrap().reticle();
    let shown = |ui: &Ui| ui.world().get::<Node>(area).unwrap().display != Display::None;
    assert!(!shown(&ui), "nothing is aimed");
    let open = ScreenColors::default().reticle;
    let mut last = f32::INFINITY;
    for share in [0.0, 0.5, 1.0] {
        ui.world_mut().insert_resource(HudReticle(Some(share)));
        ui.frames(2);
        assert!(shown(&ui));
        let node = ui.world().get::<ComputedNode>(ring).unwrap();
        let size = node.size().x * node.inverse_scale_factor();
        assert!((size - open * (1.0 - share * (1.0 - ScreenColors::default().reticle_closed))).abs() <= 1.0, "{share}: {size}");
        assert!(size < last, "closes in: {size}");
        last = size;
        assert_eq!(ui.class_of(ring).contains("full"), share >= 1.0);
    }
    let middle = |e: Entity| ui.world().get::<UiGlobalTransform>(e).unwrap().translation;
    assert!(middle(ring).distance(middle(root)) <= 1.0, "{} {}", middle(ring), middle(root));
    ui.world_mut().insert_resource(HudReticle(None));
    ui.frames(1);
    assert!(!shown(&ui));
}

/// The sneak eye: no node before the first sneaking, then a class per state, above the crosshair; gone when the player stands up.
#[test]
fn the_sneak_eye_is_there_only_while_sneaking_and_names_its_state() {
    use crate::{EyeState, StealthEye, StealthEyeParts, StealthEyePlugin, StealthEyeView};
    let mut ui = Ui::with(|app| {
        app.add_plugins(StealthEyePlugin);
    });
    let root = ui.open("hud", HudScreen);
    ui.world_mut().insert_resource(demo::hud());
    ui.frames(3);
    assert!(ui.world().get::<StealthEyeParts>(root).is_none(), "nobody sneaked yet");
    let say = |ui: &mut Ui, eye: Option<StealthEye>| {
        ui.world_mut().insert_resource(StealthEyeView(eye));
        ui.frames(60);
    };
    let mut heights = Vec::new();
    let states = [(EyeState::Shut, "hidden"), (EyeState::Half, "caution"), (EyeState::Searched, "searched"), (EyeState::Open, "detected"), (EyeState::Shut, "hidden")];
    for (state, class) in states {
        say(&mut ui, Some(StealthEye { state, level: 0.5 }));
        let parts = ui.world().get::<StealthEyeParts>(root).expect("an eye");
        let (area, lid, pupil) = (parts.area, parts.lid, parts.pupil);
        let on = |e: Entity| ui.world().get::<Node>(e).unwrap().display != Display::None;
        assert!(on(area) && ui.class_of(lid).contains(class) && ui.class_of(pupil).contains(class), "{state:?}: {}", ui.class_of(lid));
        assert_eq!(on(pupil), state != EyeState::Shut);
        let node = ui.world().get::<ComputedNode>(lid).unwrap();
        heights.push(node.size().y);
        let middle = |e: Entity| ui.world().get::<UiGlobalTransform>(e).unwrap().translation;
        assert!(middle(lid).y + node.size().y * 0.5 < middle(root).y, "above the crosshair");
        assert!((middle(lid).x - middle(root).x).abs() <= 1.0);
    }
    assert!(heights[..4].is_sorted_by(|a, b| a < b) && (heights[4] - heights[0]).abs() < 0.5, "{heights:?}");
    // The searching pupil moves, and stays inside the outline; reduced motion keeps it where it is.
    say(&mut ui, Some(StealthEye { state: EyeState::Searched, level: 0.7 }));
    let parts = ui.world().get::<StealthEyeParts>(root).unwrap();
    let (lid, pupil) = (parts.lid, parts.pupil);
    let off = |ui: &Ui| {
        let at = |e: Entity| ui.world().get::<UiGlobalTransform>(e).unwrap().translation.x;
        let half = |e: Entity| ui.world().get::<ComputedNode>(e).unwrap().size().x * 0.5;
        assert!((at(pupil) - at(lid)).abs() + half(pupil) <= half(lid), "inside");
        at(pupil) - at(lid)
    };
    let mut way = Vec::new();
    for _ in 0..240 {
        ui.frames(1);
        way.push(off(&ui));
    }
    assert!(way.iter().any(|x| *x > 2.0) && way.iter().any(|x| *x < -2.0), "{way:?}");
    ui.world_mut().resource_mut::<sf_ui_bevy::motion::UiFeel>().style.reduce = true;
    ui.frames(3);
    let still = off(&ui);
    ui.frames(20);
    assert!(still > 2.0 && (off(&ui) - still).abs() < 0.01);
    say(&mut ui, None);
    let area = ui.world().get::<StealthEyeParts>(root).unwrap().area;
    assert_eq!(ui.world().get::<Node>(area).unwrap().display, Display::None);
}

// ---------------------------------------------------------------- idle cost

#[derive(Resource, Default)]
struct Touched(Vec<String>);

type Touch = Or<(
    Changed<Node>,
    Changed<Text>,
    Changed<TextSpan>,
    Changed<sf_ui_css::UiClass>,
    Changed<TextColor>,
)>;

fn count_touched(touched: Query<(Entity, Option<&Name>), Touch>, mut out: ResMut<Touched>) {
    out.0.extend(
        touched
            .iter()
            .map(|(e, n)| n.map_or_else(|| format!("{e}"), ToString::to_string)),
    );
}

#[test]
fn idle_screens_touch_nothing() {
    let mut ui = Ui::with(|app| {
        app.init_resource::<Touched>()
            .add_systems(Last, count_touched);
    });
    demo::register_gameplay(&mut ui.world_mut().resource_mut::<UiKeymap>().0);
    ui.world_mut().insert_resource(demo::hud());
    ui.open("hud", HudScreen);
    let check = |ui: &mut Ui, what: &str| {
        ui.frames(5);
        ui.world_mut().resource_mut::<Touched>().0.clear();
        ui.frames(3);
        let touched = std::mem::take(&mut ui.world_mut().resource_mut::<Touched>().0);
        assert!(touched.is_empty(), "{what} touched {touched:?} while idle");
    };
    check(&mut ui, "hud");
    let root = open_dialogue(&mut ui);
    check(&mut ui, "dialogue");
    ui.world_mut().despawn(root);
    ui.world_mut()
        .resource_mut::<ScreenStackRes>()
        .0
        .close("dialogue");
    let root = open_inventory(&mut ui, 200);
    check(&mut ui, "inventory");
    ui.world_mut().despawn(root);
    ui.world_mut()
        .resource_mut::<ScreenStackRes>()
        .0
        .close("inventory");
    let root = open_journal(&mut ui);
    check(&mut ui, "journal");
    ui.world_mut().despawn(root);
    ui.world_mut()
        .resource_mut::<ScreenStackRes>()
        .0
        .close("journal");
    let root = open_keybinds(&mut ui);
    check(&mut ui, "keybinds");
    ui.world_mut().despawn(root);
    ui.world_mut()
        .resource_mut::<ScreenStackRes>()
        .0
        .close("keybinds");
    ui.open("pause", PauseMenuScreen::new(PauseMenuModel::default()));
    check(&mut ui, "pause");
    ui.world_mut()
        .resource_mut::<ScreenStackRes>()
        .0
        .close("pause");
    let model = OptionsModel::from_settings(&demo::registry(), None, None);
    let root = ui.open("options", OptionsScreen::new(model));
    check(&mut ui, "options");
    ui.world_mut().despawn(root);
    ui.world_mut()
        .resource_mut::<ScreenStackRes>()
        .0
        .close("options");
    ui.open("main_menu", MainMenuScreen::new(demo::main_menu()));
    check(&mut ui, "main menu");
}

/// Frame times with an open screen (whole app update: input, UI layout, text, screens), on
/// whatever machine runs it. `cargo test -p sf_ui_screens -- --ignored --nocapture`.
#[test]
#[ignore = "timing report, run on demand"]
fn timing_screens() {
    let mut ui = Ui::new();
    let time = |ui: &mut Ui, frames: u32| {
        let t = std::time::Instant::now();
        for _ in 0..frames {
            ui.app.update();
        }
        t.elapsed() / frames
    };
    let root = open_inventory(&mut ui, 1000);
    ui.frames(10);
    let idle = time(&mut ui, 60);
    ui.set_button(GamepadButton::DPadDown, true);
    let scroll = time(&mut ui, 120);
    ui.set_button(GamepadButton::DPadDown, false);
    ui.frames(2);
    let scrolled = ui
        .world()
        .get::<InventoryScreen>(root)
        .unwrap()
        .grid
        .scroll();
    println!(
        "inventory 1000 stacks: idle frame {idle:?}, held-down scroll frame {scroll:?} (scrolled {scrolled} px)"
    );
    ui.world_mut().despawn(root);
    ui.world_mut()
        .resource_mut::<ScreenStackRes>()
        .0
        .close("inventory");
    let root = open_journal(&mut ui);
    ui.frames(5);
    let idle = time(&mut ui, 60);
    let t = std::time::Instant::now();
    ui.tap(GamepadButton::LeftTrigger);
    let turn = t.elapsed();
    println!("journal: idle frame {idle:?}, page turn (3 frames) {turn:?}");
    ui.world_mut().despawn(root);
    ui.world_mut()
        .resource_mut::<ScreenStackRes>()
        .0
        .close("journal");
    open_dialogue(&mut ui);
    let idle = time(&mut ui, 60);
    println!("dialogue: idle frame {idle:?}");
}

// ---------------------------------------------------------------- dialogue action buttons

#[derive(Resource, Default)]
struct DialogueRequests(Vec<sf_rpg_ui::DialogueRequest>);

fn collect_dialogue(
    mut events: MessageReader<DialogueRequestEvent>,
    mut out: ResMut<DialogueRequests>,
) {
    out.0.extend(events.read().map(|e| e.request.clone()));
}

#[test]
fn dialogue_action_buttons_and_submenu() {
    use sf_rpg_ui::{ActionId, ActionOption, DialogueAction, DialogueRequest};

    let mut ui = Ui::with(|app| {
        app.init_resource::<DialogueRequests>()
            .add_systems(Update, collect_dialogue.after(ScreenSystems::Input));
    });
    let root = open_dialogue(&mut ui);
    let id = ActionId::new;
    ui.world_mut()
        .get_mut::<DialogueScreen>(root)
        .unwrap()
        .view
        .set_actions(vec![
            DialogueAction::new("barter", "Barter"),
            DialogueAction::new("persuade", "Persuade").with_submenu(vec![
                ActionOption::new("admire", "Admire"),
                ActionOption::new("bribe", "Bribe").enabled(false),
            ]),
            DialogueAction::new("train", "Train").enabled(false),
        ]);
    ui.frames(2);

    // One button each, in the host's order; disabled and submenu classes; no submenu yet.
    let parts = dialogue(&ui, root).1;
    let buttons: Vec<Entity> = parts.actions().map(|(_, e)| e).collect();
    let (barter, persuade, train) = (
        parts.action(&id("barter")).unwrap(),
        parts.action(&id("persuade")).unwrap(),
        parts.action(&id("train")).unwrap(),
    );
    assert_eq!(buttons, [barter, persuade, train]);
    assert_eq!(ui.text_of(barter), "Barter");
    assert!(ui.class_of(persuade).contains("submenu"));
    assert!(ui.class_of(train).contains("disabled"));
    assert!(
        ui.world()
            .get::<bevy_ui::InteractionDisabled>(train)
            .is_some()
    );
    assert!(parts.submenu().is_none());

    // Focus on a button mirrors into InputFocus.
    ui.world_mut()
        .get_mut::<DialogueScreen>(root)
        .unwrap()
        .view
        .set_focus(DialogueFocus::Action(id("barter")));
    ui.frames(1);
    assert_eq!(ui.focus(), Some(barter));

    // Pointer on "Persuade": its submenu opens, focus on the first enabled option.
    ui.world_mut().trigger(Activate { entity: persuade });
    ui.frames(2);
    let parts = dialogue(&ui, root).1;
    let page = parts.submenu().expect("submenu drawn");
    let admire = parts.submenu_option(&id("admire")).unwrap();
    let bribe = parts.submenu_option(&id("bribe")).unwrap();
    assert_eq!(ui.focus(), Some(admire));
    assert!(ui.class_of(bribe).contains("disabled"));
    assert_eq!(parts.action(&id("persuade")), Some(persuade), "buttons kept");

    // It stands where the topics were: they are not there, and a press on one does nothing.
    let before = parts.entries().count();
    let row = parts.topics().next().unwrap().1;
    ui.world_mut().trigger(Activate { entity: row });
    ui.frames(2);
    assert_eq!(dialogue(&ui, root).1.entries().count(), before);
    assert_eq!(dialogue(&ui, root).1.submenu(), Some(page));

    // Back closes it: the panel goes, focus back on its button.
    ui.tap(GamepadButton::East);
    assert!(dialogue(&ui, root).1.submenu().is_none());
    assert!(ui.world().get_entity(page).is_err());
    assert_eq!(ui.focus(), Some(persuade));

    // Reopen and confirm the option with the gamepad: one request, the page stays for another try.
    ui.world_mut().trigger(Activate { entity: persuade });
    ui.frames(2);
    ui.tap(GamepadButton::South);
    assert!(dialogue(&ui, root).1.submenu().is_some());
    assert!(ui.class_of(persuade).contains("selected"));
    // A button without a submenu sends its request at once, and leaves the page.
    ui.world_mut().trigger(Activate { entity: barter });
    ui.frames(2);
    assert!(dialogue(&ui, root).1.submenu().is_none());
    assert!(!ui.class_of(persuade).contains("selected"));
    let requests = &ui.world().resource::<DialogueRequests>().0;
    assert!(requests.contains(&DialogueRequest::Action {
        action: id("persuade"),
        option: Some(id("admire")),
    }));
    assert!(requests.contains(&DialogueRequest::Action {
        action: id("barter"),
        option: None,
    }));

    // New actions re-sync by key: kept buttons keep their entity.
    ui.world_mut()
        .get_mut::<DialogueScreen>(root)
        .unwrap()
        .view
        .set_actions(vec![DialogueAction::new("barter", "Barter")]);
    ui.frames(2);
    let parts = dialogue(&ui, root).1;
    assert_eq!(parts.actions().count(), 1);
    assert_eq!(parts.action(&id("barter")), Some(barter));
}

/// Main menu entry art and the version slot.
#[path = "tests_main_menu_art.rs"]
mod main_menu_art;

#[test]
fn dialogue_option_rows_are_numbered_greyed_and_pickable() {
    let mut ui = Ui::new();
    let root = open_dialogue(&mut ui);
    let row = |value, label: &str, tags: &[&str], enabled| sf_rpg_ui::OptionRowView {
        value,
        label: label.into(),
        tags: tags.iter().map(|t| (*t).to_owned()).collect(),
        enabled,
        band: None,
    };
    ui.world_mut()
        .get_mut::<DialogueScreen>(root)
        .unwrap()
        .view
        .set_options(vec![row(1, "Convince him", &["Persuasion 35/40"], false), row(3, "Leave", &[], true)]);
    ui.frames(2);
    let (_, parts) = dialogue(&ui, root);
    let (locked, leave) = (parts.option(0).unwrap(), parts.option(1).unwrap());
    assert_eq!(ui.text_of(locked), "1. [Persuasion 35/40] Convince him");
    assert_eq!(ui.text_of(leave), "2. Leave");
    assert!(ui.world().get::<bevy_ui::InteractionDisabled>(locked).is_some());
    assert!(ui.world().get::<bevy_ui::InteractionDisabled>(leave).is_none());
    ui.world_mut().trigger(Activate { entity: leave });
    ui.frames(2);
    let (screen, _) = dialogue(&ui, root);
    assert!(
        screen.view.entries().any(|e| matches!(&e.kind, sf_rpg_ui::EntryKind::Chosen { label } if label == "Leave")),
        "the pick is echoed"
    );
}

/// The category band shows the keys that change it at its ends, as the player's keyboard prints them.
#[test]
fn carry_band_shows_its_keys() {
    let mut ui = Ui::new();
    let root = open_carry(&mut ui, 40);
    let [before, after] = carry(&ui, root).tab_keys;
    assert_eq!((ui.text_of(before), ui.text_of(after)), ("Q".to_owned(), "E".to_owned()));
    let band = rect_of(&ui, with_class(&ui, root, "sf-carry-tabs")[0]);
    assert!(rect_of(&ui, before).1.x <= band.0.x && rect_of(&ui, after).0.x >= band.1.x, "one at each end");
    ui.world_mut().resource_mut::<UiKeymap>().0.key_names = sf_ui::KeyNames::for_windows_layout(0x040C);
    ui.frames(2);
    assert_eq!((ui.text_of(before), ui.text_of(after)), ("A".to_owned(), "E".to_owned()));
}

/// Focus, use and refusal play their rows on the frame they happen; a pooled cell that shows another item drops its motion;
/// the reason of a refusal goes with the focus.
#[test]
fn carry_feel_plays_its_rows() {
    use bevy_ecs::message::Messages;
    use sf_ui::motion::{FeelDef, FeelTable, Motion};
    use sf_records::RecordId;
    use sf_ui_bevy::motion::{UiCue, UiFeel, UiMotion};
    let mut ui = Ui::new();
    let row = |id: &str, motion, seconds: &str| {
        let sound = Some(RecordId::new(id));
        (RecordId::new(id), FeelDef { motion: Some(motion), time: Some(seconds.to_owned()), sound, sounds: Vec::new(), volume: None })
    };
    let table = vec![
        row("inventory.focus", Motion::Slide, "long"),
        row("inventory.use", Motion::Pop, "long"),
        row("inventory.refuse", Motion::Shake, "long"),
    ];
    let times = [("long".to_owned(), 1000.0)].into();
    ui.world_mut().insert_resource(UiFeel { table: FeelTable(table), times, ..Default::default() });
    let root = open_carry(&mut ui, 1000);
    ui.frames(3);
    let cues = |ui: &mut Ui| -> Vec<String> {
        ui.world_mut().resource_mut::<Messages<UiCue>>().drain().map(|c| c.cue.as_str().to_owned()).collect()
    };
    cues(&mut ui);

    let stacks: Vec<_> = ui.world_mut().get_mut::<InventoryScreen>(root).unwrap().view.visible().to_vec();
    let (first, second) = (stacks[0], stacks[1]);
    ui.world_mut().get_mut::<InventoryScreen>(root).unwrap().view.set_focus(Some(second));
    ui.frames(1);
    assert_eq!(cues(&mut ui), ["inventory.focus"], "on the same frame");
    let frame = with_class(&ui, root, "sf-carry-focus")[0];
    assert!(ui.world().get::<UiMotion>(frame).is_some(), "the frame slides");

    ui.world_mut().get_mut::<InventoryScreen>(root).unwrap().answer(second, InventoryOutcome::Refused("a reason".into()));
    ui.frames(1);
    assert_eq!(cues(&mut ui), ["inventory.refuse"]);
    let moving = |ui: &Ui| with_class(ui, root, "sf-carry-icon").into_iter().filter(|e| ui.world().get::<UiMotion>(*e).is_some()).count();
    assert_eq!(moving(&ui), 1, "its cell shakes");
    assert_eq!(ui.text_of(carry(&ui, root).line), "a reason");
    ui.world_mut().get_mut::<InventoryScreen>(root).unwrap().grid.scroll_to(4000.0);
    ui.frames(2);
    assert_eq!(moving(&ui), 0, "the cells show other items: at rest");
    ui.world_mut().get_mut::<InventoryScreen>(root).unwrap().view.set_focus(Some(first));
    ui.frames(1);
    assert_ne!(ui.text_of(carry(&ui, root).line), "a reason", "the reason goes with the focus");
}

/// The facts line under the focused item: the `inv.stat` rows whose `facts` show at its value (Always; Below a limit), then
/// weight and value; there whenever an item is focused, no key; the focus change updates it.
#[test]
fn carry_facts_line_follows_the_focus() {
    let mut ui = Ui::new();
    let root = open_carry(&mut ui, 40);
    let facts = carry(&ui, root).facts;
    let stack_where = |ui: &mut Ui, pick: &dyn Fn(&str, Option<f64>) -> bool| {
        let mut screen = ui.world_mut().get_mut::<InventoryScreen>(root).unwrap();
        let visible = screen.view.visible().to_vec();
        *visible.iter().find(|s| screen.view.row(**s).is_some_and(|r| pick(r.stack.item.as_str(), r.info.stat("damage")))).unwrap()
    };
    let low = stack_where(&mut ui, &|item, d| item.starts_with("blade") && d.is_some_and(|d| d < 9.0));
    let high = stack_where(&mut ui, &|item, d| item.starts_with("blade") && d.is_some_and(|d| d >= 9.0));
    let helm = stack_where(&mut ui, &|item, _| item.starts_with("helm"));
    let bread = stack_where(&mut ui, &|item, _| item.starts_with("bread"));
    let focus = |ui: &mut Ui, s| {
        ui.world_mut().get_mut::<InventoryScreen>(root).unwrap().view.set_focus(Some(s));
        ui.frames(2);
    };
    focus(&mut ui, low);
    assert!(shown(&ui, facts));
    let text = ui.text_of(facts);
    assert!(text.starts_with("Damage ") && text.ends_with("Weight 8   Value 40"), "below its limit, damage shows: {text}");
    focus(&mut ui, high);
    assert_eq!(ui.text_of(facts), "Weight 8   Value 40", "at or over its limit, it does not");
    focus(&mut ui, helm);
    let text = ui.text_of(facts);
    assert!(text.starts_with("Armour ") && text.ends_with("Weight 4   Value 25"), "always: {text}");
    focus(&mut ui, bread);
    assert_eq!(ui.text_of(facts), "Weight 0.5   Value 2", "no stat, no part");
}

/// A held press uses the same stack again after the pause, only for a verb that repeats, and stops when the focus leaves it.
#[test]
fn carry_held_use_repeats_on_its_stack_only() {
    use bevy_ecs::message::Messages;
    use sf_ui_inventory::Verb;
    let mut ui = Ui::new();
    ui.world_mut().resource_mut::<InventoryGridStyle>().repeat = [0.0, 0.0];
    let root = open_carry(&mut ui, 40);
    ui.frames(3);
    let uses = |ui: &mut Ui| {
        let sent = ui.world_mut().resource_mut::<Messages<InventoryEvent>>().drain().collect::<Vec<_>>();
        sent.into_iter().filter(|e| matches!(e.intent, InventoryIntent::Use(_))).count()
    };
    for repeats in [true, false] {
        let seen = ui.world_mut().get_mut::<InventoryScreen>(root).unwrap().view.visible().to_vec();
        let screen = ui.world().get::<InventoryScreen>(root).unwrap();
        let stacks: Vec<_> = seen.into_iter().filter(|s| screen.primary(*s).is_some_and(|v| v.verb.repeats() == repeats)).collect();
        assert!(!stacks.is_empty(), "an item whose verb repeats: {repeats} ({:?} does)", Verb::Use);
        let cell = ui.world().get::<InventoryParts>(root).unwrap().cell_of(stacks[0]).unwrap();
        ui.world_mut().entity_mut(cell).insert(bevy_ui::Pressed);
        ui.world_mut().trigger(Activate { entity: cell });
        uses(&mut ui);
        ui.frames(1);
        assert_eq!(uses(&mut ui), usize::from(repeats));
        let other = ui.world_mut().get_mut::<InventoryScreen>(root).unwrap().view.visible().iter().copied().find(|s| *s != stacks[0]);
        ui.world_mut().get_mut::<InventoryScreen>(root).unwrap().view.set_focus(other);
        ui.frames(2);
        assert_eq!(uses(&mut ui), 0, "the focus left it");
        ui.world_mut().entity_mut(cell).remove::<bevy_ui::Pressed>();
    }
}

/// A use that opens a screen over the bag (a book's page) covers the pressed cell: its release never arrives, and the use
/// must not come again when that screen closes.
#[test]
fn a_held_use_ends_when_another_screen_covers_the_bag() {
    use bevy_ecs::message::Messages;
    use sf_ui_inventory::Verb;
    let mut ui = Ui::new();
    ui.world_mut().resource_mut::<InventoryGridStyle>().repeat = [0.0, 0.0];
    let root = open_carry(&mut ui, 40);
    ui.frames(3);
    let seen = ui.world_mut().get_mut::<InventoryScreen>(root).unwrap().view.visible().to_vec();
    let screen = ui.world().get::<InventoryScreen>(root).unwrap();
    let stack = seen.into_iter().find(|s| screen.primary(*s).is_some_and(|v| v.verb == Verb::Use)).unwrap();
    let cell = ui.world().get::<InventoryParts>(root).unwrap().cell_of(stack).unwrap();
    ui.world_mut().entity_mut(cell).insert(bevy_ui::Pressed);
    ui.world_mut().trigger(Activate { entity: cell });
    ui.world_mut().resource_scope(|world, mut open: Mut<ScreenStackRes>| {
        open.0.push(&world.resource::<UiRegistryRes>().0, "journal").unwrap();
    });
    ui.frames(2);
    ui.world_mut().resource_mut::<ScreenStackRes>().0.close("journal");
    ui.world_mut().resource_mut::<Messages<InventoryEvent>>().clear();
    ui.frames(3);
    let again = ui.world_mut().resource_mut::<Messages<InventoryEvent>>().drain().filter(|e| matches!(e.intent, InventoryIntent::Use(_))).count();
    assert_eq!(again, 0);
}

/// A part that knows no theme gets its name as its class.
#[test]
fn a_bare_part_is_styled_by_its_name() {
    let mut ui = Ui::new();
    let bare = ui.world_mut().spawn(sf_ui_bevy::UiPart("zorp-page")).id();
    ui.frames(1);
    assert_eq!(ui.world().get::<sf_ui_css::UiClass>(bare), Some(&sf_ui_css::UiClass::new("zorp-page")));
}

/// The last piece used while the input is still held: the focus goes to the stack now at its place, and that one is not used.
#[test]
fn carry_held_use_stops_when_the_stack_is_empty() {
    use bevy_ecs::message::Messages;
    let mut ui = Ui::new();
    ui.world_mut().resource_mut::<InventoryGridStyle>().repeat = [0.0, 0.0];
    let root = open_carry(&mut ui, 40);
    let by_kind = sf_ui_inventory::InventorySort { field: "category".into(), descending: false };
    ui.world_mut().get_mut::<InventoryScreen>(root).unwrap().view.set_sort(Some(by_kind));
    ui.frames(3);
    let seen = ui.world_mut().get_mut::<InventoryScreen>(root).unwrap().view.visible().to_vec();
    let screen = ui.world().get::<InventoryScreen>(root).unwrap();
    let repeats = |s: &sf_rpg::StackId| screen.primary(*s).is_some_and(|v| v.verb.repeats());
    let at = (0..seen.len() - 1).find(|i| repeats(&seen[*i]) && repeats(&seen[i + 1])).expect("two stacks to use side by side");
    let (stack, next) = (seen[at], seen[at + 1]);
    let cell = ui.world().get::<InventoryParts>(root).unwrap().cell_of(stack).unwrap();
    ui.world_mut().get_mut::<InventoryScreen>(root).unwrap().view.set_focus(Some(stack));
    ui.frames(2);
    // Held by the key and by the pointer at once: neither may go on.
    ui.set_button(GamepadButton::South, true);
    ui.world_mut().entity_mut(cell).insert(bevy_ui::Pressed);
    ui.frames(2);
    let held = ui.world_mut().resource_mut::<Messages<InventoryEvent>>().drain().filter(|e| e.intent == InventoryIntent::Use(stack)).count();
    assert!(held > 0, "the held key uses it");
    ui.world_mut().resource_mut::<Messages<InventoryEvent>>().clear();
    ui.world_mut().resource_scope(|world, mut demo: Mut<DemoInventory>| {
        let count = demo.loadout.inventory().stacks().iter().find(|s| s.id == stack).unwrap().count;
        demo.loadout.take(stack, count).unwrap();
        let mut screen = world.get_mut::<InventoryScreen>(root).unwrap();
        screen.view.sync(&demo.loadout, &demo.equip.table, &demo.catalog);
    });
    ui.frames(5);
    assert_eq!(ui.world().get::<InventoryScreen>(root).unwrap().view.focus(), Some(next));
    let used: Vec<_> = ui.world_mut().resource_mut::<Messages<InventoryEvent>>().drain().filter(|e| matches!(e.intent, InventoryIntent::Use(_))).collect();
    assert!(used.is_empty(), "{used:?}");
}

/// The mouse rests on a slot for `slot_hover` seconds before it is focused, and the item's picture stands in for a body the
/// camera can't see, once (not beside its own picture too).
#[test]
fn the_wear_view_waits_on_a_hovered_slot_and_stands_the_item_in_for_the_body() {
    let mut ui = Ui::new();
    let root = open_carry(&mut ui, 12);
    let slot = |label: &str, order| sf_ui_inventory::SlotLayout { label: label.into(), icon: None, order, all: false };
    {
        let mut screen = ui.world_mut().get_mut::<InventoryScreen>(root).unwrap();
        let mut data = screen.data.clone();
        data.slots = vec![("head".into(), slot("Head", 0)), ("hand".into(), slot("Hand", 1))];
        screen.set_data(data);
        screen.switch_view();
    }
    ui.frames(4);
    let at = |ui: &Ui| ui.world().get::<InventoryScreen>(root).unwrap().wear_slot().unwrap().as_str().to_owned();
    let second = ui.world().get::<WearParts>(root).unwrap().slot(1).unwrap();
    for (seconds, want) in [(1000.0, "head"), (0.0, "hand")] {
        ui.world_mut().resource_mut::<InventoryGridStyle>().slot_hover = seconds;
        hover(&mut ui, second);
        ui.frames(2);
        assert_eq!(at(&ui), want, "after {seconds} s on the slot");
        unhover(&mut ui, second);
    }

    let stage = ui.world().get::<WearParts>(root).unwrap().stage();
    let dim = ui.world().get::<ViewSlide>(root).unwrap().dim().expect("the screen's dim");
    assert_eq!(ui.world().get::<WearStage>(root).unwrap().dim, dim, "the stage's dim is the screen's");
    assert!(ui.world().get::<Node>(stage).is_some() && ui.world().get::<Node>(dim).is_some(), "the host's nodes for the stage and its dim");
}

/// The Wear view: the switch is in both legends with its key, slots go up and down, items left and right, the main verb asks
/// for the focused item in the focused slot, an empty slot says so, and the Carry view comes back on its tab and focus.
#[test]
fn the_wear_view_dresses_slots_and_keeps_the_carry_view() {
    use sf_rpg::RecordId;
    let mut ui = Ui::new();
    let root = open_carry(&mut ui, 12);
    let slot = |label: &str, order| sf_ui_inventory::SlotLayout { label: label.into(), icon: None, order, all: false };
    {
        let mut screen = ui.world_mut().get_mut::<InventoryScreen>(root).unwrap();
        let mut data = screen.data.clone();
        data.slots = vec![
            (RecordId::new("head"), slot("Head", 0)),
            (RecordId::new("hand"), slot("Hand", 1)),
            (RecordId::new("tail"), slot("Tail", 2)),
        ];
        screen.set_data(data);
        screen.view.set_tab(1);
    }
    ui.frames(3);
    ui.tap(GamepadButton::DPadRight);
    ui.frames(2);
    let before = { let s = ui.world().get::<InventoryScreen>(root).unwrap(); (s.view.tab(), s.view.focus()) };
    assert!(!carry_verbs(&ui, root).iter().any(|v| v.contains("Equipment")), "the other view is the header's: {:?}", carry_verbs(&ui, root));

    ui.tap(GamepadButton::LeftTrigger2);
    ui.frames(4);
    let wear = |ui: &Ui| ui.world().get::<WearParts>(root).map(|p| (p.name(), p.slot(1))).expect("the Wear view");
    assert!(ui.world().get::<InventoryParts>(root).is_none(), "one view at a time");
    let screen = |ui: &Ui| { let s = ui.world().get::<InventoryScreen>(root).unwrap(); (s.wear_slot().cloned(), s.focused(), s.fitting().to_vec()) };
    let (head, helm, helms) = screen(&ui);
    assert_eq!(head, Some(RecordId::new("head")));
    assert!(helms.len() > 1 && helm.is_some(), "{helms:?}");
    assert!(!carry_verbs(&ui, root).iter().any(|h| h.contains("Inventory")), "the header says it, not the line of keys");

    ui.tap(GamepadButton::DPadDown);
    ui.frames(2);
    let (hand, blade, blades) = screen(&ui);
    assert_eq!(hand, Some(RecordId::new("hand")));
    let step = if blades.last() == blade.as_ref() { GamepadButton::DPadLeft } else { GamepadButton::DPadRight };
    ui.tap(step);
    ui.frames(2);
    let next = screen(&ui).1.unwrap();
    assert_ne!(Some(next), blade, "left and right go through the items");
    ui.world_mut().resource_mut::<Messages<InventoryEvent>>().clear();
    ui.set_button(GamepadButton::South, true);
    ui.frames(1);
    let asked: Vec<_> = ui.world_mut().resource_mut::<Messages<InventoryEvent>>().drain().map(|e| e.intent).collect();
    assert!(asked.contains(&InventoryIntent::Wear { stack: next, slot: RecordId::new("hand") }), "{asked:?}");
    ui.set_button(GamepadButton::South, false);
    ui.frames(2);

    ui.tap(GamepadButton::DPadDown);
    ui.frames(2);
    assert_eq!(screen(&ui).1, None);
    assert_eq!(ui.text_of(wear(&ui).0), "Nothing you carry fits here");

    ui.tap(GamepadButton::LeftTrigger2);
    ui.frames(4);
    let s = ui.world().get::<InventoryScreen>(root).unwrap();
    assert_eq!((s.layout, s.view.tab(), s.view.focus()), (InventoryLayout::Carry, before.0, before.1));
    assert!(ui.world().get::<WearParts>(root).is_none() && inventory(&ui, root).1.carry().is_some());
}

/// Drop has its own button and is never what a click does: a stack asks how many, all of it to start with, Back asks
/// nothing of the host, a confirmed count goes out, and an item whose category does not offer it ignores the button.
#[test]
fn a_drop_asks_how_many_and_never_comes_from_the_main_action() {
    let mut ui = Ui::new();
    let root = open_carry(&mut ui, 12);
    ui.tap(GamepadButton::West);
    assert!(inventory(&ui, root).0.count_dialog().is_none(), "the first item's category has no Drop");
    ui.tap(GamepadButton::DPadRight);
    ui.tap(GamepadButton::DPadRight);
    let bread = inventory(&ui, root).0.focused().unwrap();
    // Read in the press's own frame: messages are gone two frames later.
    let press = |ui: &mut Ui, button| -> Vec<InventoryIntent> {
        ui.world_mut().resource_mut::<Messages<InventoryEvent>>().clear();
        ui.set_button(button, true);
        ui.frames(1);
        let sent = ui.world_mut().resource_mut::<Messages<InventoryEvent>>().drain().map(|e| e.intent).collect();
        ui.set_button(button, false);
        ui.frames(2);
        sent
    };
    assert_eq!(press(&mut ui, GamepadButton::South), [InventoryIntent::Use(bread)], "the main action");
    assert!(inventory(&ui, root).0.count_dialog().is_none(), "the main action");
    ui.tap(GamepadButton::West);
    let (what, stack, picker) = *inventory(&ui, root).0.count_dialog().expect("how many?");
    assert_eq!((what, stack, picker.value(), picker.max()), (CountFor::Drop, bread, 5, 5));
    assert!(press(&mut ui, GamepadButton::East).is_empty());
    assert!(inventory(&ui, root).0.count_dialog().is_none());
    ui.tap(GamepadButton::West);
    ui.tap(GamepadButton::DPadLeft);
    assert_eq!(inventory(&ui, root).0.count_dialog().unwrap().2.value(), 4);
    assert_eq!(press(&mut ui, GamepadButton::South), [InventoryIntent::Drop { stack: bread, count: 4 }]);
}

/// The two views as one place with two tabs (inventory.md "Two views"): header, slide, sounds, whole body first.
mod slide_tests {
    use super::*;
    use bevy_ecs::message::Messages;
    use sf_records::RecordId as Id;
    use sf_ui::motion::{FeelDef, FeelTable, Motion};
    use sf_ui_bevy::motion::{UiCue, UiFeel};

    /// Two slots on the open Carry view, and a switch row of `seconds` with two cues.
    fn dressed(seconds: f32) -> (Ui, Entity) {
        let mut ui = Ui::new();
        let root = open_carry(&mut ui, 12);
        let slot = |label: &str, order| sf_ui_inventory::SlotLayout { label: label.into(), icon: None, order, all: false };
        {
            let mut screen = ui.world_mut().get_mut::<InventoryScreen>(root).unwrap();
            let mut data = screen.data.clone();
            data.slots = vec![("head".into(), slot("Head", 0)), ("hand".into(), slot("Hand", 1))];
            screen.set_data(data);
        }
        let row = FeelDef { motion: Some(Motion::Glide), time: Some("page".into()), sound: Some(Id::new("flip")), sounds: vec![Id::new("flop")], volume: None };
        let table = FeelTable(vec![(Id::new("inventory.switch_view"), row)]);
        ui.world_mut().insert_resource(UiFeel { table, times: [("page".to_owned(), seconds)].into(), ..Default::default() });
        ui.frames(3);
        (ui, root)
    }

    fn header(ui: &Ui, root: Entity) -> (Entity, [Entity; 2], Entity) {
        ui.world().get::<ViewHeader>(root).expect("the header").parts()
    }

    fn layout(ui: &Ui, root: Entity) -> InventoryLayout {
        ui.world().get::<InventoryScreen>(root).unwrap().layout
    }

    #[test]
    fn the_header_is_the_same_node_in_both_views_and_a_click_or_the_key_switches() {
        let (mut ui, root) = dressed(0.0);
        let (row, tabs, glyph) = header(&ui, root);
        let words = |ui: &Ui| tabs.map(|t| ui.text_of(with_class(ui, t, "sf-inventory-view-tab-name")[0]));
        assert_eq!(words(&ui), ["Equipment", "Inventory"]);
        assert!(shown(&ui, row));
        let edge = |ui: &Ui| tabs.map(|t| ui.class_of(t).contains("selected"));
        let (carry_edge, carry_glyph) = (edge(&ui), ui.text_of(glyph));
        assert!(carry_edge[1], "the open tab is marked");
        assert!(!carry_edge[0]);

        ui.world_mut().trigger(Activate { entity: tabs[0] });
        ui.frames(4);
        assert_eq!(layout(&ui, root), InventoryLayout::Wear);
        assert_eq!(header(&ui, root), (row, tabs, glyph), "the same node");
        assert_eq!(edge(&ui), [carry_edge[1], carry_edge[0]], "the mark moved to the other tab");
        assert_eq!(ui.text_of(glyph), carry_glyph);

        ui.tap(GamepadButton::LeftTrigger2);
        ui.frames(3);
        assert_eq!(layout(&ui, root), InventoryLayout::Carry, "the key switches back");
        ui.world_mut().trigger(Activate { entity: tabs[1] });
        ui.frames(3);
        assert_eq!(layout(&ui, root), InventoryLayout::Carry, "the open tab does nothing");
    }

    #[test]
    fn the_leaving_view_takes_no_input_and_goes_with_its_stage_when_it_is_out() {
        let (mut ui, root) = dressed(0.1);
        ui.tap(GamepadButton::LeftTrigger2);
        ui.frames(2);
        let stage = ui.world().get::<WearStage>(root).unwrap().stage;
        ui.tap(GamepadButton::LeftTrigger2);
        ui.frames(2);
        let slide = ui.world().get::<ViewSlide>(root).unwrap();
        let leaving = slide.leaving();
        assert_eq!(leaving.len(), 1);
        assert!(slide.keeps_stage() && ui.world().get::<WearStage>(root).is_some(), "the stage stays while the page is going");
        assert!(ui.world().get::<Node>(stage).is_some());
        let mut open = vec![leaving[0]];
        while let Some(e) = open.pop() {
            assert!(ui.world().get::<Pickable>(e).is_some_and(|p| !p.is_hoverable), "{e:?} takes the pointer");
            assert!(ui.world().get::<sf_ui_bevy::UiFocusable>(e).is_none(), "{e:?} takes the focus");
            open.extend(ui.world().get::<Children>(e).into_iter().flatten().copied());
        }
        assert!(ui.world().get::<UiTransform>(leaving[0]).is_some_and(|t| t.translation != Val2::ZERO), "it is moving");
        ui.frames(20);
        assert!(ui.world().get::<ViewSlide>(root).unwrap().leaving().is_empty());
        assert!(ui.world().get_entity(leaving[0]).is_err() && ui.world().get_entity(stage).is_err(), "page and stage are gone");
        assert!(ui.world().get::<WearStage>(root).is_none());
        assert!(ui.world().get::<InventoryParts>(root).is_some());
    }

    #[test]
    fn a_second_press_turns_the_slide_round_and_the_new_view_works_at_once() {
        let (mut ui, root) = dressed(0.5);
        ui.tap(GamepadButton::LeftTrigger2);
        ui.frames(3);
        ui.tap(GamepadButton::LeftTrigger2);
        ui.frames(1);
        let slide = ui.world().get::<ViewSlide>(root).unwrap();
        assert_eq!(slide.leaving().len(), 1, "only the page that is going");
        assert_eq!(layout(&ui, root), InventoryLayout::Carry);
        assert!(ui.world().get::<InventoryParts>(root).is_some(), "the Bag answers at once");
        ui.tap(GamepadButton::DPadRight);
        ui.frames(60);
        assert!(ui.world().get::<ViewSlide>(root).unwrap().leaving().is_empty());
    }

    fn x_of(ui: &Ui, e: Entity) -> f32 {
        match ui.world().get::<UiTransform>(e).map(|t| t.translation.x) {
            Some(Val::Px(v)) => v,
            _ => 0.0,
        }
    }

    /// One frame of `ms` milliseconds.
    fn frame_of(ui: &mut Ui, ms: u64) {
        ui.world_mut().insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(ms)));
        ui.frames(1);
    }

    /// While a page leaves, it is exactly one screen width from the page that shows, however uneven the frames, and the
    /// screen's dim (the node behind both pages) neither moves nor goes.
    fn check_apart(ui: &Ui, root: Entity, dim: Entity) {
        let slide = ui.world().get::<ViewSlide>(root).unwrap();
        assert_eq!(slide.dim(), Some(dim), "one dim for the screen's whole life");
        assert!(ui.world().get::<Node>(dim).is_some() && x_of(ui, dim) == 0.0, "the dim stays still");
        let current = slide.current().unwrap();
        for old in slide.leaving() {
            let gap = (x_of(ui, old) - x_of(ui, current)).abs();
            assert!((gap - f32::from(u16::try_from(TARGET.x).unwrap_or(0))).abs() < 0.01, "the pages are {gap} apart");
        }
    }

    /// No slide (its time at 0, or no row at all): the new page stands in its place at once, with reduced motion too.
    #[test]
    fn without_a_slide_the_new_page_is_there_at_once() {
        for (row, reduce) in [(true, false), (true, true), (false, false), (false, true)] {
            let (mut ui, root) = dressed(0.0);
            let mut feel = ui.world_mut().resource_mut::<UiFeel>();
            feel.style.reduce = reduce;
            if !row {
                feel.table = FeelTable::default();
            }
            for to in [InventoryLayout::Wear, InventoryLayout::Carry] {
                ui.tap(GamepadButton::LeftTrigger2);
                ui.frames(3);
                assert_eq!(layout(&ui, root), to);
                let slide = ui.world().get::<ViewSlide>(root).unwrap();
                assert!(slide.leaving().is_empty(), "the old page went at once");
                assert!(x_of(&ui, slide.current().unwrap()).abs() < 0.01, "{to:?} is off the screen (a row: {row}, reduced: {reduce})");
            }
        }
    }

    const UNEVEN: [u64; 12] = [16, 3, 70, 8, 120, 16, 5, 40, 16, 90, 2, 16];

    #[test]
    fn the_pages_stay_one_width_apart_in_both_directions_and_the_dim_stays_still() {
        let (mut ui, root) = dressed(0.4);
        let dim = ui.world().get::<ViewSlide>(root).unwrap().dim().expect("a dim");
        assert_eq!(ui.world().get::<ChildOf>(dim).map(ChildOf::parent), Some(root), "the dim is the screen's, not a page's");
        for to in [InventoryLayout::Wear, InventoryLayout::Carry] {
            ui.set_button(GamepadButton::LeftTrigger2, true);
            frame_of(&mut ui, 16);
            ui.set_button(GamepadButton::LeftTrigger2, false);
            assert_eq!(layout(&ui, root), to);
            let mut seen = 0;
            for ms in UNEVEN.into_iter().cycle().take(40) {
                check_apart(&ui, root, dim);
                seen += usize::from(!ui.world().get::<ViewSlide>(root).unwrap().leaving().is_empty());
                frame_of(&mut ui, ms);
            }
            assert!(seen >= 3, "a slide was seen: {seen} frames");
            assert!(ui.world().get::<ViewSlide>(root).unwrap().leaving().is_empty(), "and it ends");
        }
    }

    #[test]
    fn a_turn_round_keeps_the_pages_apart_and_the_dim_still() {
        let (mut ui, root) = dressed(0.4);
        let dim = ui.world().get::<ViewSlide>(root).unwrap().dim().unwrap();
        for ms in [16, 50, 7, 33] {
            ui.set_button(GamepadButton::LeftTrigger2, true);
            frame_of(&mut ui, ms);
            ui.set_button(GamepadButton::LeftTrigger2, false);
            frame_of(&mut ui, ms * 2);
            check_apart(&ui, root, dim);
        }
        for ms in UNEVEN.into_iter().cycle().take(40) {
            check_apart(&ui, root, dim);
            frame_of(&mut ui, ms);
        }
        assert!(ui.world().get::<ViewSlide>(root).unwrap().leaving().is_empty());
    }

    #[test]
    fn the_page_turns_play_in_turn() {
        let (mut ui, root) = dressed(0.0);
        ui.world_mut().resource_mut::<Messages<UiCue>>().clear();
        let mut heard = Vec::new();
        for _ in 0..3 {
            ui.set_button(GamepadButton::LeftTrigger2, true);
            for down in [true, false, false, false] {
                ui.set_button(GamepadButton::LeftTrigger2, down);
                ui.frames(1);
                heard.extend(ui.world_mut().resource_mut::<Messages<UiCue>>().drain().map(|c| c.cue.as_str().to_owned()));
            }
        }
        assert_eq!(heard, ["flip", "flop", "flip"], "{root:?}");
    }

    #[test]
    fn the_character_view_shows_the_whole_body_until_a_slot_is_hovered_or_chosen() {
        let (mut ui, root) = dressed(0.0);
        let aimed = |ui: &Ui| ui.world().get::<InventoryScreen>(root).unwrap().wear_aimed();
        ui.tap(GamepadButton::LeftTrigger2);
        ui.frames(3);
        assert!(!aimed(&ui), "the whole body on opening");
        ui.world_mut().resource_mut::<InventoryGridStyle>().slot_hover = 0.0;
        let second = ui.world().get::<WearParts>(root).unwrap().slot(1).unwrap();
        hover(&mut ui, second);
        assert!(aimed(&ui), "the mouse rests on a slot");
        unhover(&mut ui, second);
        ui.frames(2);
        assert!(aimed(&ui), "it stays on it when the mouse goes on to the items");
        ui.tap(GamepadButton::DPadDown);
        ui.frames(2);
        assert!(aimed(&ui), "a slot chosen with pad or keys stays");
        ui.tap(GamepadButton::LeftTrigger2);
        ui.tap(GamepadButton::LeftTrigger2);
        ui.frames(3);
        assert!(!aimed(&ui), "reopened on the whole body, the last slot only marked");
    }

    fn screen(ui: &Ui, root: Entity) -> &InventoryScreen {
        ui.world().get::<InventoryScreen>(root).unwrap()
    }

    /// The shown footer verbs of the Wear view.
    fn carry_or_wear_hints(ui: &Ui, root: Entity) -> Vec<String> {
        carry_verbs(ui, root)
    }

    /// "See all" (R, pad Y) on a slot of the Character view opens the bag cut to what fits that slot, with a chip and a verb
    /// to take the cut off; the Character tab returns to that slot, on it.
    #[test]
    fn see_all_cuts_the_bag_to_the_slot_and_the_character_tab_returns_to_it() {
        let (mut ui, root) = dressed(0.0);
        let everything = visible(&mut ui, root);
        ui.tap(GamepadButton::LeftTrigger2);
        ui.frames(3);
        let wear = |ui: &Ui| {
            let s = ui.world().get::<InventoryScreen>(root).unwrap();
            (s.wear_slot().cloned(), s.fitting().to_vec())
        };
        let (slot, fitting) = wear(&ui);
        assert!(!fitting.is_empty() && fitting.len() < everything.len(), "the demo has something that fits and something that does not");
        assert!(carry_or_wear_hints(&ui, root).iter().any(|h| h == "See all"), "{:?}", carry_or_wear_hints(&ui, root));

        ui.tap(GamepadButton::North);
        ui.frames(4);
        assert_eq!(layout(&ui, root), InventoryLayout::Carry);
        assert_eq!(screen(&ui, root).view.fit(), slot.as_ref());
        let mut cut = visible(&mut ui, root);
        let mut want = fitting.clone();
        cut.sort_by_key(|s| s.0);
        want.sort_by_key(|s| s.0);
        assert_eq!(cut, want, "only what fits the slot");
        let chip = with_class(&ui, root, "sf-carry-fit")[0];
        assert!(shown(&ui, chip), "the cut is visible");
        assert!(carry_verbs(&ui, root).iter().any(|v| v == "Show all"), "{:?}", carry_verbs(&ui, root));

        // The chip clears it.
        ui.world_mut().trigger(Activate { entity: chip });
        ui.frames(3);
        assert_eq!(screen(&ui, root).view.fit(), None);
        assert_eq!(visible(&mut ui, root).len(), everything.len());
        assert!(!shown(&ui, chip));

        // Cut again: the other tab brings the character view back on that slot, and the cut is gone.
        ui.tap(GamepadButton::LeftTrigger2);
        ui.tap(GamepadButton::North);
        ui.frames(4);
        assert_eq!(screen(&ui, root).view.fit(), slot.as_ref());
        ui.tap(GamepadButton::LeftTrigger2);
        ui.frames(4);
        assert_eq!(layout(&ui, root), InventoryLayout::Wear);
        assert_eq!(wear(&ui).0, slot);
        assert!(screen(&ui, root).wear_aimed(), "the camera goes to the slot");
        assert_eq!(screen(&ui, root).view.fit(), None);
    }
}

/// The slots of the Wear view: a click only selects, right click and X take off, the marker follows the focus (W3 A2, A3).
mod slot_tests {
    use super::*;
    use bevy::picking::events::PointerPress;
    use bevy::picking::pointer::PointerButton;
    use bevy_ecs::message::Messages;
    use bevy_ui_widgets::Activate;

    /// The Wear view open on three slots: the first blade and helm of the demo are worn.
    fn worn() -> (Ui, Entity, Vec<bool>) {
        let mut ui = Ui::new();
        let root = open_carry(&mut ui, 12);
        let slot = |label: &str, order| sf_ui_inventory::SlotLayout { label: label.into(), icon: None, order, all: false };
        {
            let mut screen = ui.world_mut().get_mut::<InventoryScreen>(root).unwrap();
            let mut data = screen.data.clone();
            data.slots = vec![("head".into(), slot("Head", 0)), ("hand".into(), slot("Hand", 1)), ("tail".into(), slot("Tail", 2))];
            screen.set_data(data);
        }
        ui.frames(3);
        ui.tap(GamepadButton::LeftTrigger2);
        ui.frames(6);
        let screen = ui.world().get::<InventoryScreen>(root).unwrap();
        let wears: Vec<bool> = (0..3).map(|i| screen.take_off_intent(i).is_some()).collect();
        (ui, root, wears)
    }

    fn sent(ui: &mut Ui) -> Vec<InventoryIntent> {
        ui.world_mut().resource_mut::<Messages<InventoryEvent>>().drain().map(|e| e.intent).collect()
    }

    /// Press, one frame (the messages live two), release.
    fn press(ui: &mut Ui, button: GamepadButton) {
        ui.world_mut().resource_mut::<Messages<InventoryEvent>>().clear();
        ui.set_button(button, true);
        ui.frames(1);
    }

    fn right_click(ui: &mut Ui, entity: Entity) {
        let (pointer, hit) = pointer_hit(ui);
        ui.world_mut().trigger(PointerPress { entity, pointer, hit, button: PointerButton::Secondary, count: 1 });
        ui.frames(1);
    }

    fn focused_slot(ui: &Ui, root: Entity) -> usize {
        ui.world().get::<InventoryScreen>(root).unwrap().wear.slot
    }

    fn hints(ui: &Ui, root: Entity) -> Vec<String> {
        carry_verbs(ui, root)
    }

    #[test]
    fn a_click_on_a_slot_only_selects_and_right_click_or_x_take_off() {
        let (mut ui, root, wears) = worn();
        let slots: Vec<Entity> = (0..3).map(|i| ui.world().get::<WearParts>(root).unwrap().slot(i).unwrap()).collect();
        let worn_at = wears.iter().position(|w| *w).expect("the demo wears something in a slot");
        let empty_at = wears.iter().position(|w| !*w).expect("and one slot is empty");
        sent(&mut ui);

        // A click on the slot the keys are already on, and on one the mouse rests on: nothing worn changes.
        let here = focused_slot(&ui, root);
        for target in [here, worn_at, empty_at, worn_at] {
            hover(&mut ui, slots[target]);
            ui.frames(60);
            ui.world_mut().trigger(Activate { entity: slots[target] });
            ui.frames(2);
            assert_eq!(focused_slot(&ui, root), target, "a click selects");
            assert!(sent(&mut ui).is_empty(), "a click on slot {target} changes nothing worn");
        }

        // Right click takes off what the slot wears; on an empty one nothing.
        let intent = ui.world().get::<InventoryScreen>(root).unwrap().take_off_intent(worn_at).unwrap();
        right_click(&mut ui, slots[worn_at]);
        assert_eq!(sent(&mut ui), std::slice::from_ref(&intent));
        right_click(&mut ui, slots[empty_at]);
        assert!(sent(&mut ui).is_empty(), "an empty slot has nothing to take off");

        // X on the focused slot, the hint with it only when something is worn there.
        let on = |ui: &mut Ui, i: usize| {
            for b in [GamepadButton::LeftThumb, GamepadButton::South] {
                ui.set_button(b, false);
            }
            ui.world_mut().get_mut::<InventoryScreen>(root).unwrap().focus_slot(i);
            ui.frames(3);
        };
        let take_off = |ui: &Ui| hints(ui, root).iter().any(|h| h.contains("Take off"));
        on(&mut ui, worn_at);
        assert!(take_off(&ui), "{:?}", hints(&ui, root));
        assert_eq!(hints(&ui, root).iter().filter(|h| h.contains("Take off")).count(), 1, "named once");
        press(&mut ui, GamepadButton::LeftThumb);
        assert!(sent(&mut ui).contains(&intent), "X takes it off");
        on(&mut ui, empty_at);
        assert!(!take_off(&ui), "{:?}", hints(&ui, root));
        press(&mut ui, GamepadButton::LeftThumb);
        assert!(sent(&mut ui).is_empty(), "X on an empty slot does nothing");

        // Enter still does what the footer says: wears the focused item in the slot.
        on(&mut ui, worn_at);
        let wear = ui.world().get::<InventoryScreen>(root).unwrap().wear_focused();
        ui.world_mut().resource_mut::<Messages<InventoryEvent>>().clear();
        press(&mut ui, GamepadButton::South);
        let asked = sent(&mut ui);
        if let Some(wear) = wear {
            assert!(asked.contains(&wear), "{asked:?} for {wear:?}");
        }

        // A click on an item of the row wears it.
        let screen = ui.world().get::<InventoryScreen>(root).unwrap();
        let slot_id = screen.wear_slot().cloned().unwrap();
        let stack = screen.fitting().iter().copied().find(|s| Some(*s) != screen.worn_here()).expect("another item fits");
        let cell = ui.world().get::<WearParts>(root).unwrap().cell_of(stack).expect("its cell");
        sent(&mut ui);
        ui.world_mut().trigger(Activate { entity: cell });
        ui.frames(1);
        let asked = sent(&mut ui);
        assert!(asked.contains(&InventoryIntent::Wear { stack, slot: slot_id }), "{asked:?}");
    }

    fn mark_top(ui: &Ui, root: Entity) -> (Val, Display) {
        let mark = with_class(ui, root, "sf-wear-mark")[0];
        let node = ui.world().get::<Node>(mark).unwrap();
        (node.top, node.display)
    }

    #[test]
    fn the_marker_stands_at_the_focused_slot_after_mouse_keys_and_a_switch() {
        let (mut ui, root, _) = worn();
        let at = |ui: &Ui, i: usize| match mark_top_of_slot(ui, root, i) { Val::Vh(v) => v, _ => panic!() };
        let top = |ui: &Ui| match mark_top(ui, root).0 { Val::Vh(v) => v, other => panic!("{other:?}") };
        let check = |ui: &Ui, how: &str| {
            let i = focused_slot(ui, root);
            assert_eq!(mark_top(ui, root).1, Display::Flex, "{how}: shown");
            assert!((top(ui) - at(ui, i)).abs() < 1e-3, "{how}: the mark at {} for slot {i}", top(ui));
        };
        check(&ui, "on opening");
        ui.tap(GamepadButton::DPadDown);
        check(&ui, "key");
        let slot2 = ui.world().get::<WearParts>(root).unwrap().slot(2).unwrap();
        hover(&mut ui, slot2);
        ui.frames(60);
        assert_eq!(focused_slot(&ui, root), 2);
        check(&ui, "mouse");
        ui.tap(GamepadButton::DPadUp);
        check(&ui, "key after mouse");
        for _ in 0..2 {
            ui.tap(GamepadButton::LeftTrigger2);
            ui.frames(30);
        }
        check(&ui, "after a round trip of the views");
    }

    /// Where the mark stands for slot `i`: the same arithmetic as the host's, from the slot cells' own size.
    fn mark_top_of_slot(ui: &Ui, root: Entity, i: usize) -> Val {
        let mark = with_class(ui, root, "sf-wear-mark")[0];
        let node = ui.world().get::<Node>(mark).unwrap();
        let Val::Vh(side) = node.height else { panic!("{:?}", node.height) };
        Val::Vh((side + wear::GAP) * f32::from(u8::try_from(i).unwrap_or(0)))
    }
}

/// The Character view's "All" entry (inventory-next C): the first entry, whole body, every wearable in a grid.
mod all_tests {
    use super::*;
    use bevy_ecs::message::Messages;
    use bevy_ui_widgets::Activate;
    use sf_rpg::RecordId;

    /// The Wear view open on [all, head, hand, tail] over `stacks` demo stacks.
    pub(super) fn opened(stacks: usize) -> (Ui, Entity) {
        let mut ui = Ui::new();
        let root = open_carry(&mut ui, stacks);
        let slot = |label: &str, order, all| sf_ui_inventory::SlotLayout { label: label.into(), icon: None, order, all };
        {
            let mut screen = ui.world_mut().get_mut::<InventoryScreen>(root).unwrap();
            let mut data = screen.data.clone();
            data.slots = vec![
                ("all".into(), slot("All", -1, true)),
                ("head".into(), slot("Head", 0, false)),
                ("hand".into(), slot("Hand", 1, false)),
                ("tail".into(), slot("Tail", 2, false)),
            ];
            screen.set_data(data);
            screen.switch_view();
        }
        ui.frames(6);
        (ui, root)
    }

    pub(super) fn screen(ui: &Ui, root: Entity) -> &InventoryScreen {
        ui.world().get::<InventoryScreen>(root).unwrap()
    }

    fn at(ui: &Ui, root: Entity) -> String {
        screen(ui, root).wear_slot().unwrap().as_str().to_owned()
    }

    pub(super) fn sent(ui: &mut Ui) -> Vec<InventoryIntent> {
        ui.world_mut().resource_mut::<Messages<InventoryEvent>>().drain().map(|e| e.intent).collect()
    }

    #[test]
    fn the_view_opens_on_all_with_the_whole_body_and_the_marker_there() {
        let (ui, root) = opened(12);
        assert_eq!((at(&ui, root), screen(&ui, root).on_all(), screen(&ui, root).wear_aimed()), ("all".to_owned(), true, false));
        let mark = with_class(&ui, root, "sf-wear-mark")[0];
        let node = ui.world().get::<Node>(mark).unwrap();
        assert_eq!((node.top, node.display), (Val::Vh(0.0), Display::Flex), "the marker stands on the first entry");
        assert!(screen(&ui, root).focused().is_some(), "the grid has a focused item");
    }

    #[test]
    fn the_list_holds_exactly_the_wearables_grouped_by_slot_with_worn_first() {
        let (ui, root) = opened(12);
        let s = screen(&ui, root);
        let list = s.fitting();
        // The demo: three helms (fit head) and three blades (fit hand); bread and trinkets fit nothing.
        assert_eq!(list.len(), 6, "{list:?}");
        let fits = |i: usize| s.view.row(list[i]).unwrap().info.fits[0].as_str().to_owned();
        assert!((0..3).all(|i| fits(i) == "head") && (3..6).all(|i| fits(i) == "hand"), "groups in the slots' order");
        for group in [0..3, 3..6] {
            let worn: Vec<bool> = group.map(|i| s.view.row(list[i]).unwrap().is_equipped()).collect();
            let first_unworn = worn.iter().position(|w| !w).unwrap_or(worn.len());
            assert!(worn[first_unworn..].iter().all(|w| !w), "worn pieces lead their group: {worn:?}");
        }
    }

    #[test]
    fn keys_and_pad_reach_it_and_leave_it_and_the_camera_follows() {
        let (mut ui, root) = opened(12);
        ui.tap(GamepadButton::DPadDown);
        ui.frames(2);
        assert_eq!((at(&ui, root), screen(&ui, root).wear_aimed()), ("head".to_owned(), true));
        ui.tap(GamepadButton::DPadUp);
        ui.frames(2);
        assert_eq!((at(&ui, root), screen(&ui, root).wear_aimed()), ("all".to_owned(), false), "back on all: the whole body");
        ui.tap(GamepadButton::RightTrigger);
        ui.frames(2);
        assert_eq!(at(&ui, root), "head", "the shoulder button goes to the next entry");
        ui.tap(GamepadButton::LeftTrigger);
        ui.frames(2);
        assert_eq!((at(&ui, root), screen(&ui, root).wear_aimed()), ("all".to_owned(), false));
        assert!(carry_or_wear_hints_of(&ui, root).iter().all(|h| h != "See all"), "R is not offered on all");
    }

    fn carry_or_wear_hints_of(ui: &Ui, root: Entity) -> Vec<String> {
        carry_verbs(ui, root)
    }

    #[test]
    fn a_click_wears_or_takes_off_from_the_slot_the_piece_belongs_to_and_the_list_stays_put() {
        let (mut ui, root) = opened(12);
        let before = screen(&ui, root).fitting().to_vec();
        sent(&mut ui);
        for stack in before.clone() {
            let cell = ui.world().get::<WearParts>(root).unwrap().cell_of(stack).expect("in the window");
            hover(&mut ui, cell);
            ui.world_mut().trigger(Activate { entity: cell });
            ui.frames(1);
            let asked = sent(&mut ui);
            let s = screen(&ui, root);
            let row = s.view.row(stack).unwrap();
            let slot = row.slots.first().cloned().unwrap_or_else(|| row.info.fits[0].clone());
            assert_eq!(asked, vec![InventoryIntent::Wear { stack, slot }], "worn: it comes off where it is worn; else it goes on");
            assert_eq!(s.focused(), Some(stack), "the pointer's piece is the focused one");
            assert_eq!(s.fitting(), before.as_slice(), "no piece moves");
        }
        // X takes off the focused worn piece, and offers nothing for one that is not worn.
        let s = screen(&ui, root);
        assert_eq!(s.take_off_here().is_some(), s.worn_here().is_some());
    }

    #[test]
    fn a_thousand_wearables_bind_only_the_visible_cells_and_the_bar_scrolls() {
        let (mut ui, root) = opened(2000);
        assert_eq!(screen(&ui, root).fitting().len(), 1000);
        let bound = |ui: &Ui| ui.world().get::<WearParts>(root).unwrap().bound_cells();
        assert!(bound(&ui) < 120, "{} cells for 1000 pieces", bound(&ui));
        let thumb = screen(&ui, root).list_thumb().expect("a long list has a bar");
        assert!(thumb.1 < 0.2, "{thumb:?}");
        let last = *screen(&ui, root).fitting().last().unwrap();
        for _ in 0..200 {
            ui.tap(GamepadButton::DPadRight);
        }
        ui.frames(3);
        assert_ne!(screen(&ui, root).focused(), Some(last));
        assert!(screen(&ui, root).list_thumb().unwrap().0 > 0.0, "the window follows the focus");
        assert!(bound(&ui) < 120);
        // The bar drags the list.
        ui.world_mut().get_mut::<InventoryScreen>(root).unwrap().list_thumb_to(0.5);
        ui.frames(3);
        assert!((screen(&ui, root).list_thumb().unwrap().0 - 0.5).abs() < 0.05);
    }

    #[test]
    fn a_slot_the_mouse_rested_on_stays_chosen_when_the_mouse_goes_on() {
        let (mut ui, root) = opened(12);
        ui.world_mut().resource_mut::<InventoryGridStyle>().slot_hover = 0.0;
        let head = ui.world().get::<WearParts>(root).unwrap().slot(1).unwrap();
        hover(&mut ui, head);
        ui.frames(2);
        assert_eq!((at(&ui, root), screen(&ui, root).wear_aimed()), ("head".to_owned(), true));
        unhover(&mut ui, head);
        ui.frames(60);
        assert_eq!((at(&ui, root), screen(&ui, root).wear_aimed()), ("head".to_owned(), true), "no click needed");
        // Crossing another slot on the way to the items, without resting on it, changes nothing.
        ui.world_mut().resource_mut::<InventoryGridStyle>().slot_hover = 60.0;
        let hand = ui.world().get::<WearParts>(root).unwrap().slot(2).unwrap();
        hover(&mut ui, hand);
        ui.frames(2);
        unhover(&mut ui, hand);
        ui.frames(60);
        assert_eq!((at(&ui, root), screen(&ui, root).wear_aimed()), ("head".to_owned(), true));
        // "All" brings the whole body back, also by resting on it.
        ui.world_mut().resource_mut::<InventoryGridStyle>().slot_hover = 0.0;
        let all = ui.world().get::<WearParts>(root).unwrap().slot(0).unwrap();
        hover(&mut ui, all);
        unhover(&mut ui, all);
        ui.frames(2);
        assert_eq!((at(&ui, root), screen(&ui, root).wear_aimed()), ("all".to_owned(), false));
    }

    /// The Wear view on All at `size`, over many pieces.
    fn laid_out(size: UVec2) -> (Ui, Entity) {
        let mut ui = Ui::sized(size, |_| {});
        let root = open_carry(&mut ui, 400);
        let slot = |label: &str, order, all| sf_ui_inventory::SlotLayout { label: label.into(), icon: None, order, all };
        {
            let mut screen = ui.world_mut().get_mut::<InventoryScreen>(root).unwrap();
            let mut data = screen.data.clone();
            data.slots = vec![
                ("all".into(), slot("All", -1, true)),
                ("head".into(), slot("Head", 0, false)),
                ("hand".into(), slot("Hand", 1, false)),
            ];
            screen.set_data(data);
            screen.switch_view();
        }
        ui.frames(40);
        (ui, root)
    }

    /// The longest name and detail line the pack gives a piece: a name of 60 letters, an enchantment of seven effects.
    const LONG_NAME: &str = "Ebony Towershield of the Wandering Lord Whose Name Is Long Indeed";
    const LONG_LINE: &str = "Fortify Attribute Strength 10 to 50 points for 30 seconds, Resist Magicka 25%, Restore Fatigue 30 points, Fortify Health 20 points, Absorb Magicka 15 points on Strike, Chameleon 15%, Water Breathing for 120 seconds";

    /// A node's name and its corners.
    type Named = (&'static str, (Vec2, Vec2));

    /// What the panel lays out on the focused piece, at `size`: (rows shown, every node's rectangle that must not overlap).
    fn panel_rects(size: UVec2) -> (usize, Vec<Named>) {
        let (mut ui, root) = laid_out(size);
        let one = |ui: &Ui, class: &str| with_class(ui, root, class)[0];
        let (name, line) = (one(&ui, "sf-carry-name"), one(&ui, "sf-carry-line"));
        ui.world_mut().entity_mut(name).insert(Text::new(LONG_NAME));
        ui.world_mut().entity_mut(line).insert(Text::new(LONG_LINE));
        ui.frames(4);
        let rects = [
            ("header", "sf-inventory-header"),
            ("slot name", "sf-carry-tab-name"),
            ("grid", "sf-wear-items"),
            ("detail", "sf-carry-detail"),
            ("detail name", "sf-carry-name"),
            ("detail numbers", "sf-carry-numbers"),
            ("detail line", "sf-carry-line"),
        ]
        .map(|(what, class)| (what, rect_of(&ui, one(&ui, class))));
        let mut rects = rects.to_vec();
        // The room of the line of keys.
        rects.push(("footer", (Vec2::new(0.0, size.as_vec2().y - kit::KEYS_ROOM), size.as_vec2())));
        (screen(&ui, root).all_rows(), rects)
    }

    /// The All grid takes the height the detail below does not need: nothing overlaps, nothing is cut by the screen or the
    /// footer, at the owner's two sizes.
    #[test]
    fn the_all_grid_fills_what_the_detail_leaves_and_nothing_overlaps_at_1440p_and_1080p() {
        for size in [UVec2::new(2560, 1440), UVec2::new(1920, 1080)] {
            let (rows, rects) = panel_rects(size);
            println!("ROWS {size}: {rows} whole rows, grid {:?}", rects[2].1);
            let at = |what: &str| rects.iter().find(|(w, _)| *w == what).unwrap().1;
            let (grid, detail, footer, header) = (at("grid"), at("detail"), at("footer"), at("header"));
            // Top to bottom, in this order, each clear of the next.
            let order = [at("header"), at("slot name"), grid, detail, footer];
            for (i, pair) in order.windows(2).enumerate() {
                assert!(pair[0].1.y <= pair[1].0.y + 0.5, "{size}: block {i} ends at {} below where the next starts, {}", pair[0].1.y, pair[1].0.y);
            }
            // The detail's own lines stay inside it, and the last one clears the footer.
            for what in ["detail name", "detail numbers", "detail line"] {
                let r = at(what);
                assert!(r.0.y >= detail.0.y - 0.5 && r.1.y <= detail.1.y + 0.5, "{size}: {what} {r:?} leaves the detail {detail:?}");
            }
            assert!(at("detail line").1.y <= footer.0.y + 0.5, "{size}: the detail line is cut by the footer");
            assert!(footer.1.y <= size.as_vec2().y + 0.5 && header.0.y >= -0.5, "{size}: inside the screen");
            assert!(rows >= 4, "{size}: {rows} whole rows");
        }
    }

    #[test]
    fn the_bag_and_back_and_see_all_and_back_return_to_the_entry() {
        let (mut ui, root) = opened(12);
        ui.tap(GamepadButton::LeftTrigger2);
        ui.frames(4);
        ui.tap(GamepadButton::LeftTrigger2);
        ui.frames(4);
        assert_eq!((at(&ui, root), screen(&ui, root).wear_aimed()), ("all".to_owned(), false));
        assert!(!screen(&ui, root).fitting().is_empty());
        ui.tap(GamepadButton::DPadDown);
        ui.tap(GamepadButton::North);
        ui.frames(4);
        assert_eq!(screen(&ui, root).view.fit(), Some(&RecordId::new("head")));
        ui.tap(GamepadButton::LeftTrigger2);
        ui.frames(4);
        assert_eq!(at(&ui, root), "head");
        // R on all does nothing.
        ui.tap(GamepadButton::DPadUp);
        ui.frames(2);
        ui.tap(GamepadButton::North);
        ui.frames(3);
        assert_eq!((screen(&ui, root).layout, at(&ui, root)), (InventoryLayout::Wear, "all".to_owned()));
    }
}

#[path = "tests_wear_drag.rs"]
mod wear_drag;

#[path = "tests_legend.rs"]
mod tests_legend;
#[path = "tests_chargen.rs"]
mod tests_chargen;
#[path = "tests_chargen_windows.rs"]
mod tests_chargen_windows;
#[path = "tests_chargen_figure.rs"]
mod tests_chargen_figure;
#[path = "tests_craft.rs"]
mod tests_craft;
#[path = "tests_compose.rs"]
mod tests_compose;
#[path = "tests_sweet_spot.rs"]
mod sweet_spot;
#[path = "tests_feel.rs"]
mod tests_feel;
#[path = "tests_list.rs"]
mod tests_list;
#[path = "tests_rest.rs"]
mod tests_rest;
#[path = "tests_level_up.rs"]
mod tests_level_up;
#[path = "tests_sheet.rs"]
mod tests_sheet;
#[path = "tests_talk_layout.rs"]
mod tests_talk_layout;
#[path = "tests_standing.rs"]
mod tests_standing;
#[path = "tests_map.rs"]
mod tests_map;
#[path = "tests_setup.rs"]
mod tests_setup;
#[path = "tests_start.rs"]
mod tests_start;
#[path = "tests_start_run.rs"]
mod tests_start_run;
#[path = "tests_stick.rs"]
mod tests_stick;
#[path = "tests_type.rs"]
mod tests_type;
#[path = "tests_pad.rs"]
mod tests_pad;
#[path = "tests_ways_out.rs"]
mod tests_ways_out;
#[path = "tests_keybinds.rs"]
mod tests_keybinds;
