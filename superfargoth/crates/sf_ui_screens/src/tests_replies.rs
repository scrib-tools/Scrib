//! DQ-39d widget sanity (quick-replies.md "Tests"): the quick-reply panel on the HUD shows one
//! row per option with its key's glyph, a bar that shrinks with the host's tick, highlights a
//! pick then closes, fades an ignore, and touches nothing while no offer is open. Headless (UI
//! layout and text, no window or GPU), as `tests.rs`.

use std::time::Duration;

use bevy::camera::{ComputedCameraValues, RenderTargetInfo};
use bevy::input::InputPlugin;
use bevy::picking::{InteractionPlugin, PickingPlugin};
use bevy::prelude::*;
use bevy::text::TextPlugin;
use bevy::time::TimeUpdateStrategy;
use bevy::ui::UiPlugin;
use bevy_enhanced_input::prelude::*;
use sf_rpg::barks::BarkUrgency;
use sf_rpg::replies::{REPLY_IGNORE, ReplyEnd, ReplyOffer, ReplyOption, ReplyResolved};
use sf_rpg::rules::{DialogueTick, LineRef};
use sf_rpg::{ActorKey, Deadline, PlayerId, RecordId};
use sf_rpg_ui::ReplyPanel;
use sf_ui::ActionDef;
use sf_ui_bevy::{SfUiPlugin, UiKeymap, UiRegistryRes, UiScreenRoot, UiTextPlugin};

use crate::*;

const TARGET: UVec2 = UVec2::new(1600, 1000);
const GUARD: ActorKey = ActorKey(7);
const CONTEXT: &str = "quick_replies";
/// A confirmation of 0.1 s: closed after a handful of 16 ms frames.
const CONFIRM_S: f32 = 0.1;

fn id(s: &str) -> RecordId {
    RecordId::new(s)
}

fn offer() -> ReplyOffer {
    let option = |value: i32, slot: &str| ReplyOption {
        value,
        slot: id(slot),
        rule: id(&format!("reply.guard.{slot}")),
        label: Some(LineRef { topic: id("reply"), response: id(&format!("reply.guard.{slot}")) }),
        too_far: false,
    };
    ReplyOffer {
        id: 9,
        speaker: GUARD,
        player: PlayerId::HOST,
        set: id("guard"),
        urgency: BarkUrgency::Greet,
        options: vec![option(0, "pass"), option(1, "retort"), option(2, "talk")].into_iter().collect(),
        deadline: Deadline { at_tick: DialogueTick(150), default: REPLY_IGNORE },
        opened: DialogueTick(100),
    }
}

fn panel() -> ReplyPanel {
    let label = |l: &LineRef| match l.response.as_str() {
        "reply.guard.pass" => Some("Just passing through.".to_owned()),
        "reply.guard.retort" => Some("Mind your own business.".to_owned()),
        _ => Some("I'd like a word.".to_owned()),
    };
    // The fallback key names (the keymap's glyph wins when it has one).
    let key = |action: &str| format!("<{action}>");
    ReplyPanel::new(&offer(), &label, &key, CONFIRM_S)
}

fn resolved(end: ReplyEnd) -> ReplyResolved {
    ReplyResolved { player: PlayerId::HOST, speaker: GUARD, set: id("guard"), end, rule: None, tick: DialogueTick(120) }
}

struct Ui {
    app: App,
    panel: Entity,
}

impl Ui {
    fn new() -> Self {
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
        .add_plugins(SfScreensPlugin)
        .insert_resource(UiRegistryRes(demo::registry()))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(16)));
        app.world_mut().spawn((
            Camera2d,
            Camera {
                computed: ComputedCameraValues {
                    target_info: Some(RenderTargetInfo { physical_size: TARGET, scale_factor: 1.0 }),
                    ..default()
                },
                viewport: Some(bevy::camera::Viewport { physical_size: TARGET, ..default() }),
                ..default()
            },
        ));
        app.finish();
        // Only the first reply action is bound: the others show the view-model's fallback.
        app.world_mut()
            .resource_mut::<UiKeymap>()
            .0
            .register(ActionDef::button(CONTEXT, "reply_1", ["key:Digit1"]))
            .expect("valid action");
        let root = app.world_mut().spawn((UiScreenRoot("hud".into()), HudScreen)).id();
        app.update();
        let panel = app
            .world()
            .get::<Children>(root)
            .into_iter()
            .flatten()
            .copied()
            .find(|c| app.world().get::<ReplyPanelParts>(*c).is_some())
            .expect("a reply panel under the HUD root");
        Self { app, panel }
    }

    fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.app.update();
        }
    }

    fn parts(&self) -> &ReplyPanelParts {
        self.app.world().get::<ReplyPanelParts>(self.panel).expect("parts")
    }

    fn display(&self, e: Entity) -> Display {
        self.app.world().get::<Node>(e).expect("node").display
    }

    fn view(&mut self) -> Mut<'_, ReplyPanelView> {
        self.app.world_mut().resource_mut::<ReplyPanelView>()
    }

    /// Each row's `(glyph, label, picked class)`.
    fn rows(&self) -> Vec<(String, String, bool)> {
        let w = self.app.world();
        let text = |e: Entity| w.get::<Text>(e).map(|t| t.0.clone()).unwrap_or_default();
        w.get::<Children>(self.parts().rows())
            .into_iter()
            .flatten()
            .map(|row| {
                let kids = w.get::<Children>(*row).expect("row parts");
                let picked = w.get::<sf_ui_css::UiClass>(*row).is_some_and(|c| c.0.contains("picked"));
                (text(kids[0]), text(kids[1]), picked)
            })
            .collect()
    }

    fn bar_width(&self) -> Val {
        self.app.world().get::<Node>(self.parts().fill()).expect("fill").width
    }
}

#[test]
fn rows_bar_pick_then_close() {
    let mut ui = Ui::new();
    assert_eq!(ui.display(ui.panel), Display::None, "hidden without a view");

    ui.app.insert_resource(ReplyPanelView { panel: Some(panel()), now: DialogueTick(100), context: CONTEXT.into() });
    ui.frames(2);
    assert_eq!(ui.display(ui.panel), Display::Flex);
    assert_eq!(
        ui.rows(),
        [
            ("1".to_owned(), "Just passing through.".to_owned(), false),
            ("<reply_2>".to_owned(), "Mind your own business.".to_owned(), false),
            ("<reply_3>".to_owned(), "I'd like a word.".to_owned(), false),
        ],
        "keymap glyph for the bound action, the fallback for the others"
    );
    assert_eq!(ui.bar_width(), Val::Percent(100.0));

    // Half the window gone: the bar at half.
    ui.view().now = DialogueTick(125);
    ui.frames(1);
    assert_eq!(ui.bar_width(), Val::Percent(50.0));

    // The host reports the pick: the row is highlighted, the bar hides, then the panel closes.
    ui.view().panel.as_mut().expect("panel").resolved(&resolved(ReplyEnd::Picked(id("retort"))));
    ui.frames(1);
    assert!(ui.rows()[1].2, "the picked row is classed picked");
    assert_eq!(ui.display(ui.parts().track()), Display::None, "no bar once picked");
    ui.frames(10);
    assert!(ui.app.world().resource::<ReplyPanelView>().panel.is_none(), "closed after the confirmation");
    assert_eq!(ui.display(ui.panel), Display::None);
    assert!(ui.rows().is_empty());
}

#[test]
fn an_ignore_fades_then_closes() {
    let mut ui = Ui::new();
    ui.app.insert_resource(ReplyPanelView { panel: Some(panel()), now: DialogueTick(100), context: CONTEXT.into() });
    ui.frames(2);
    ui.view().panel.as_mut().expect("panel").resolved(&resolved(ReplyEnd::Ignored));
    ui.frames(2);
    let w = ui.app.world();
    let row = w.get::<Children>(ui.parts().rows()).expect("rows")[0];
    let label = w.get::<Children>(row).expect("row parts")[1];
    let alpha = w.get::<TextColor>(label).expect("color").0.alpha();
    assert!(alpha > 0.0 && alpha < 1.0, "fading: {alpha}");
    ui.frames(10);
    assert!(ui.app.world().resource::<ReplyPanelView>().panel.is_none());
    assert_eq!(ui.display(ui.panel), Display::None);
}

#[test]
fn a_row_out_of_reach_is_muted_until_the_player_is_near() {
    let mut ui = Ui::new();
    ui.app.insert_resource(ReplyPanelView { panel: Some(panel()), now: DialogueTick(100), context: CONTEXT.into() });
    ui.frames(2);
    let look = |ui: &Ui| {
        let w = ui.app.world();
        let row = w.get::<Children>(ui.parts().rows()).expect("rows")[2];
        let label = w.get::<Children>(row).expect("row parts")[1];
        let disabled = w.get::<sf_ui_css::UiClass>(row).is_some_and(|c| c.0.contains("disabled"));
        (w.get::<TextColor>(label).expect("color").0, disabled)
    };
    let near = look(&ui);
    assert!(!near.1);
    let mut far = offer();
    far.options[2].too_far = true;
    ui.view().panel.as_mut().expect("panel").refresh(&far);
    ui.frames(1);
    assert_eq!(look(&ui), (ui.app.world().resource::<ScreenColors>().muted, true));
    ui.view().panel.as_mut().expect("panel").refresh(&offer());
    ui.frames(1);
    assert_eq!(look(&ui), near);
}

#[test]
fn a_cancel_closes_at_once() {
    let mut ui = Ui::new();
    ui.app.insert_resource(ReplyPanelView { panel: Some(panel()), now: DialogueTick(100), context: CONTEXT.into() });
    ui.frames(2);
    ui.view().panel.as_mut().expect("panel").resolved(&resolved(ReplyEnd::Cancelled));
    ui.frames(1);
    assert!(ui.app.world().resource::<ReplyPanelView>().panel.is_none());
    assert_eq!(ui.display(ui.panel), Display::None);
}
