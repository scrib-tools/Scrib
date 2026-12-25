//! Headless sanity tests of the service screens (trade, service list): they spawn, bind
//! their view-models, and a pad step yields the expected `ServiceRequest`. Same app shape as
//! `tests.rs` (UI layout and text, no window or GPU, a synthetic gamepad, the demo data).

use std::time::Duration;

use bevy::camera::{ComputedCameraValues, RenderTargetInfo};
use bevy::input::InputPlugin;
use bevy::input::gamepad::{Gamepad, GamepadButton};
use bevy::picking::{InteractionPlugin, PickingPlugin};
use bevy::prelude::*;
use bevy::text::{TextPlugin, TextSpan};
use bevy::time::TimeUpdateStrategy;
use bevy::ui::UiPlugin;
use bevy_enhanced_input::prelude::*;
use bevy_input_focus::InputFocus;
use sf_rpg::service::{
    Currency, EntryDetail, EntryId, EntryState, LabelRef, MerchantMoney, ServiceEntry,
    ServiceEventKind, ServiceKind, ServiceRequest, SessionId, Side, TradeConfig, TradeLine,
    TradeRefusal,
};
use sf_rpg::{ActorKey, Attrs, RecordId, StackId};
use sf_rpg_ui::{ServiceListView, TradePane, TradeView};
use sf_ui_bevy::{ScreenStackRes, SfUiPlugin, UiRegistryRes, UiScreenRoot, UiTextPlugin};

use crate::demo::{self, DemoContainer, DemoInventory};
use crate::*;

const TARGET: UVec2 = UVec2::new(1600, 1000);
const SESSION: SessionId = SessionId(4);

#[derive(Resource, Default)]
struct Intents(Vec<ServiceIntent>);

fn collect(mut events: MessageReader<ServiceScreenEvent>, mut seen: ResMut<Intents>) {
    seen.0.extend(events.read().map(|e| e.intent.clone()));
}

struct Ui {
    app: App,
    pad: Entity,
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
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            16,
        )))
        .init_resource::<Intents>()
        .add_systems(Update, collect.after(ScreenSystems::Sync));
        app.world_mut().spawn((
            Camera2d,
            Camera {
                computed: ComputedCameraValues {
                    target_info: Some(RenderTargetInfo {
                        physical_size: TARGET,
                        scale_factor: 1.0,
                    }),
                    ..default()
                },
                viewport: Some(bevy::camera::Viewport {
                    physical_size: TARGET,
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

    /// Spawns a screen root with `bundle` and opens it under `id` (a demo registry screen).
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

    fn tap(&mut self, button: GamepadButton) {
        for down in [true, false] {
            let mut pad = self.app.world_mut().get_mut::<Gamepad>(self.pad).unwrap();
            if down {
                pad.digital_mut().press(button);
            } else {
                pad.digital_mut().release(button);
            }
            pad.analog_mut().set(button, if down { 1.0 } else { 0.0 });
            self.app.update();
        }
        self.app.update();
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

    fn take_intents(&mut self) -> Vec<ServiceIntent> {
        std::mem::take(&mut self.world_mut().resource_mut::<Intents>().0)
    }

    /// Whether the screen `id` still takes input.
    fn is_open(&self, id: &str) -> bool {
        self.world()
            .resource::<ScreenStackRes>()
            .0
            .input_target()
            .is_some_and(|t| t.id.as_str() == id)
    }
}

// ---------------------------------------------------------------- trade

/// The demo chest as the provider (every stack priced 10), the demo player (every stack 5).
/// A trader's twelve goods and the player's.
pub(crate) fn trade_screen() -> TradeScreen {
    let mut inventory = DemoInventory::new(8);
    inventory.loadout.add(RecordId::new("gold"), 100, Attrs::new()).unwrap();
    let chest = DemoContainer::default();
    let config = TradeConfig {
        currency: Currency {
            item: RecordId::new("gold"),
        },
        haggle: true,
    };
    let mut view = TradeView::new(
        SESSION,
        chest.view(&inventory),
        inventory.view(),
        &config,
        MerchantMoney::Pool(500),
    );
    for (pane, price) in [(TradePane::Provider, 10), (TradePane::Player, 5)] {
        let stacks: Vec<StackId> = view.pane(pane).rows().iter().map(|(k, _)| *k).collect();
        view.set_prices(pane, stacks.into_iter().map(|s| (s, Some(price))));
    }
    TradeScreen::new(view).with_title("Trader")
}

fn open_trade() -> (Ui, Entity) {
    let mut ui = Ui::new();
    let root = ui.open("container", trade_screen());
    (ui, root)
}

fn shown(ui: &mut Ui, root: Entity, pane: TradePane) -> Vec<StackId> {
    ui.world_mut()
        .get_mut::<TradeScreen>(root)
        .unwrap()
        .view
        .shown(pane)
}

fn trade_parts(ui: &Ui, root: Entity) -> &TradeParts {
    ui.world().get::<TradeParts>(root).unwrap()
}

#[test]
fn trade_screen_roles() {
    use crate::widgets::role;
    let (mut ui, _) = open_trade();
    ui.frames(2);
    let parts: Vec<(&str, String)> = ui
        .world_mut()
        .query::<(&sf_ui_bevy::UiPart, &sf_ui_css::UiClass)>()
        .iter(ui.world())
        .map(|(p, c)| (p.0, c.0.clone()))
        .collect();
    let class = |name: &str| -> Vec<String> {
        parts
            .iter()
            .filter(|(p, _)| *p == name)
            .map(|(_, c)| c.clone())
            .collect()
    };
    let has = |name: &str, role: &str| {
        let all = class(name);
        !all.is_empty() && all.iter().all(|c| c.split_whitespace().any(|x| x == role))
    };
    assert!(has("sf-trade", role::SCREEN));
    assert!(has("sf-trade-row", role::ROW));
    // Accept keeps its frame through the disabled-state rewrite.
    assert!(has("sf-trade-accept", role::FRAMED));
    assert!(has("sf-trade-offer-reset", role::FRAMED));
    assert!(!class("sf-trade-offer").is_empty());
    assert!(!has("sf-trade-offer", role::FRAMED), "the balance is no button to press");
}

#[test]
fn trade_screen_binds_both_panes_and_stages_by_pad() {
    let (mut ui, root) = open_trade();
    let provider = shown(&mut ui, root, TradePane::Provider);
    let player = shown(&mut ui, root, TradePane::Player);
    assert!(provider.len() >= 2 && !player.is_empty());
    let parts = trade_parts(&ui, root);
    assert_eq!(parts.rows(TradePane::Provider).count(), provider.len());
    assert_eq!(parts.rows(TradePane::Player).count(), player.len());
    // The price column shows the host's quote.
    let first = parts.row_of(TradePane::Provider, provider[0]).unwrap();
    assert!(ui.text_of(first).contains("10"), "{}", ui.text_of(first));
    // The pad starts on the provider's first stack; down moves to the second.
    assert_eq!(ui.focus(), Some(first));
    ui.tap(GamepadButton::DPadDown);
    let second = trade_parts(&ui, root)
        .row_of(TradePane::Provider, provider[1])
        .unwrap();
    assert_eq!(ui.focus(), Some(second));
    // A stages it whole on the buy side.
    ui.tap(GamepadButton::South);
    let intents = ui.take_intents();
    assert!(
        matches!(
            intents.as_slice(),
            [ServiceIntent::Request(ServiceRequest::Stage {
                session,
                side: Side::Buy,
                source,
                stack,
                ..
            })] if *session == SESSION && *source == demo::CHEST && *stack == provider[1]
        ),
        "{intents:?}"
    );
}

/// The host's answer to what was staged: (side, stack, count, price) of each line, no haggling.
fn quote(ui: &mut Ui, root: Entity, lines: &[(Side, StackId, u32, i64)]) {
    let mut screen = ui.world_mut().get_mut::<TradeScreen>(root).unwrap();
    let line = |&(side, stack, count, price): &(Side, StackId, u32, i64)| {
        let pane = screen.view.pane(TradePane::of_side(side));
        let item = pane.row(stack).unwrap().stack.item.clone();
        TradeLine { side, source: pane.holder(), stack, item, attrs: Attrs::new(), count, price }
    };
    let balance = lines.iter().map(|l| if l.0 == Side::Buy { -l.3 } else { l.3 }).sum();
    let quoted = ServiceEventKind::TradeQuoted { session: SESSION, lines: lines.iter().map(line).collect(), merchant_offer: balance, balance };
    assert!(screen.view.apply_event(&quoted));
    ui.frames(2);
}

fn is_shown(ui: &Ui, entity: Entity) -> bool {
    ui.world().get::<Node>(entity).unwrap().display != Display::None
}

#[test]
fn the_deal_shows_both_totals_and_the_gold_left() {
    let (mut ui, root) = open_trade();
    let (theirs, mine) = (shown(&mut ui, root, TradePane::Provider)[0], shown(&mut ui, root, TradePane::Player)[0]);
    let gold = ui.world().get::<TradeScreen>(root).unwrap().view.player_gold();
    let [nothing, buying] = [trade_parts(&ui, root).nothing(), trade_parts(&ui, root).side(Side::Buy)];
    assert!(is_shown(&ui, nothing) && !is_shown(&ui, buying));
    assert!(ui.text_of(trade_parts(&ui, root).purse(TradePane::Player)).contains(&gold.to_string()));
    assert_eq!(ui.text_of(trade_parts(&ui, root).gold_left()), gold.to_string(), "nothing staged takes nothing");
    let stepper = trade_parts(&ui, root).stepper();
    assert!(stepper.iter().all(|b| !is_shown(&ui, *b)));

    quote(&mut ui, root, &[(Side::Buy, theirs, 1, 10), (Side::Sell, mine, 1, 4)]);
    let parts = trade_parts(&ui, root);
    let line = parts.line_of(0).expect("the staged line is in the deal");
    assert!(ui.text_of(line).ends_with("10"), "{}", ui.text_of(line));
    assert_eq!([parts.total(Side::Buy), parts.total(Side::Sell)].map(|t| ui.text_of(t)), ["10", "4"]);
    assert_eq!(ui.text_of(parts.offer()), "You pay 6");
    assert_eq!(ui.text_of(parts.gold_left()), (gold - 6).to_string());
    assert!(!is_shown(&ui, nothing) && is_shown(&ui, buying) && stepper.iter().all(|b| is_shown(&ui, *b)));
    assert!(ui.class_of(stepper[2]).contains("disabled"), "the offer is theirs: nothing to reset");

    // The step up makes the sum shown larger, also when it is the player who pays.
    for step in [GamepadButton::RightThumb, GamepadButton::DPadDown, GamepadButton::DPadDown, GamepadButton::DPadRight] {
        ui.tap(step);
    }
    assert_eq!(ui.text_of(trade_parts(&ui, root).offer()), "You pay 7");
    assert!(!ui.class_of(stepper[2]).contains("disabled"));
}

/// Dead text where the price stood, and the pad still comes to it.
#[test]
fn a_stack_wholly_in_the_deal_says_so_and_can_be_focused() {
    let (mut ui, root) = open_trade();
    let theirs = shown(&mut ui, root, TradePane::Provider);
    let all = ui.world().get::<TradeScreen>(root).unwrap().view.available(TradePane::Provider, theirs[1]);
    let row = trade_parts(&ui, root).row_of(TradePane::Provider, theirs[1]).unwrap();
    quote(&mut ui, root, &[(Side::Buy, theirs[1], all, 10)]);
    let labels = ServiceLabels::default();
    assert!(ui.text_of(row).ends_with(&labels.all_staged), "{}", ui.text_of(row));
    assert!(ui.class_of(row).contains("disabled"));
    assert_eq!(trade_parts(&ui, root).row_of(TradePane::Provider, theirs[1]), Some(row), "the row stays");
    ui.tap(GamepadButton::DPadDown);
    assert_eq!(ui.focus(), Some(row));
    // In the deal the middle still shows what was focused last.
    let about = ui.text_of(trade_parts(&ui, root).about());
    assert!(!about.is_empty());
    ui.tap(GamepadButton::RightThumb);
    assert_eq!(ui.focus(), trade_parts(&ui, root).line_of(0));
    assert_eq!(ui.text_of(trade_parts(&ui, root).about()), about);
}

#[test]
fn back_from_a_pane_cancels_the_trade() {
    let (mut ui, root) = open_trade();
    let theirs = shown(&mut ui, root, TradePane::Provider)[0];
    quote(&mut ui, root, &[(Side::Buy, theirs, 1, 10)]);
    ui.tap(GamepadButton::RightThumb);
    ui.tap(GamepadButton::East);
    assert_eq!(ui.focus(), trade_parts(&ui, root).row_of(TradePane::Provider, theirs), "from the deal back to the pane");
    assert!(ui.take_intents().is_empty());
    ui.tap(GamepadButton::East);
    assert_eq!(
        ui.take_intents(),
        vec![ServiceIntent::Request(ServiceRequest::Cancel { session: SESSION })]
    );
    assert!(!ui.is_open("container"));
}

/// Nothing to buy and nothing to sell: Accept has the focus, and one press of Back leaves.
#[test]
fn an_empty_trade_can_be_left_by_pad_and_key() {
    for pad in [true, false] {
        let mut ui = Ui::new();
        let mut inventory = DemoInventory::new(8);
        inventory.loadout = sf_rpg::Loadout::new();
        let chest = DemoContainer { loadout: sf_rpg::Loadout::new() };
        let config = TradeConfig { currency: Currency { item: RecordId::new("gold") }, haggle: true };
        let view = TradeView::new(SESSION, chest.view(&inventory), inventory.view(), &config, MerchantMoney::Unlimited);
        let root = ui.open("container", TradeScreen::new(view));
        assert_eq!(ui.focus(), Some(trade_parts(&ui, root).accept()), "pad: {pad}");
        for way in [GamepadButton::DPadLeft, GamepadButton::DPadRight, GamepadButton::DPadDown] {
            ui.tap(way);
            assert_eq!(ui.focus(), Some(trade_parts(&ui, root).accept()), "pad: {pad}");
        }
        if pad {
            ui.tap(GamepadButton::East);
        } else {
            ui.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Escape);
            ui.frames(2);
        }
        assert_eq!(ui.take_intents(), vec![ServiceIntent::Request(ServiceRequest::Cancel { session: SESSION })], "pad: {pad}");
        assert!(!ui.is_open("container"), "pad: {pad}");
    }
}

/// A refusal stands while only prices move, and goes when something else is staged.
#[test]
fn a_refusal_outlasts_a_price_but_not_a_line() {
    let (mut ui, root) = open_trade();
    let stack = shown(&mut ui, root, TradePane::Provider)[0];
    let tell = |ui: &mut Ui, event: ServiceEventKind| {
        assert!(ui.world_mut().get_mut::<TradeScreen>(root).unwrap().view.apply_event(&event));
        ui.frames(2);
        ui.text_of(trade_parts(ui, root).note())
    };
    let quoted = |count: u32, price: i64| ServiceEventKind::TradeQuoted {
        session: SESSION,
        lines: vec![TradeLine {
            side: Side::Buy,
            source: demo::CHEST,
            stack,
            item: RecordId::new("thing"),
            attrs: Attrs::new(),
            count,
            price,
        }],
        merchant_offer: -price,
        balance: -price,
    };
    let refusal = ServiceLabels::default().haggle_refused;
    tell(&mut ui, quoted(1, 10));
    let refused = ServiceEventKind::TradeRefused {
        session: SESSION,
        reason: TradeRefusal::HaggleFailed { effects: Vec::new() },
    };
    assert_eq!(tell(&mut ui, refused), refusal);
    assert_eq!(tell(&mut ui, quoted(1, 12)), refusal, "only the price moved");
    assert_ne!(tell(&mut ui, quoted(2, 24)), refusal, "one more is staged");
}

#[test]
fn trade_screen_asks_how_many() {
    let (mut ui, root) = open_trade();
    // A provider stack of more than one piece.
    let (stack, count) = {
        let mut screen = ui.world_mut().get_mut::<TradeScreen>(root).unwrap();
        let stacks = screen.view.shown(TradePane::Provider);
        let found = stacks
            .into_iter()
            .map(|s| (s, screen.view.available(TradePane::Provider, s)))
            .find(|(_, n)| *n > 1)
            .expect("the demo chest has a stack of several");
        screen.view.focus_row(TradePane::Provider, found.0);
        found
    };
    ui.frames(2);
    // X opens the count dialog (all pieces preselected), left takes one off, A stages.
    ui.tap(GamepadButton::West);
    assert!(
        ui.world()
            .get::<TradeScreen>(root)
            .unwrap()
            .view
            .count_dialog()
            .is_some()
    );
    let dialog = trade_parts(&ui, root).count_dialog();
    assert_ne!(
        ui.world().get::<Node>(dialog).unwrap().display,
        Display::None
    );
    ui.tap(GamepadButton::DPadLeft);
    ui.tap(GamepadButton::South);
    let intents = ui.take_intents();
    assert!(
        matches!(
            intents.as_slice(),
            [ServiceIntent::Request(ServiceRequest::Stage { stack: s, count: n, .. })]
                if *s == stack && *n == count - 1
        ),
        "{intents:?}"
    );
}

// ---------------------------------------------------------------- service list

fn kind() -> ServiceKind {
    ServiceKind(RecordId::new("train"))
}

fn entry(id: &str, price: i64, detail: EntryDetail) -> ServiceEntry {
    ServiceEntry {
        id: EntryId(RecordId::new(id)),
        label: LabelRef(RecordId::new(id)),
        detail,
        price,
        state: EntryState::Available,
    }
}

fn entries() -> Vec<ServiceEntry> {
    vec![
        entry("cheap", 10, EntryDetail::Text(LabelRef(RecordId::new("note")))),
        entry("dear", 999, EntryDetail::Text(LabelRef(RecordId::new("note")))),
        entry(
            "trip",
            20,
            EntryDetail::Destination {
                place: LabelRef(RecordId::new("town")),
                hours: 2,
            },
        ),
    ]
}

/// Three offers: one to buy at once, one too dear, one that asks first.
pub(crate) fn list_screen() -> ServiceListScreen {
    let mut view = ServiceListView::new(
        ActorKey(7),
        kind(),
        LabelRef(RecordId::new("trainer")),
        1.0,
        10.0,
    );
    view.set_player_gold(100);
    view.set_entries(entries());
    ServiceListScreen::new(view)
}

#[test]
fn service_list_buys_skips_disabled_rows_and_confirms_travel() {
    let mut ui = Ui::new();
    let root = ui.open("inventory", list_screen());
    let id = |s: &str| EntryId(RecordId::new(s));
    let row = |ui: &Ui, s: &str| {
        ui.world()
            .get::<ServiceListParts>(root)
            .unwrap()
            .row(&id(s))
            .unwrap()
    };
    assert_eq!(
        ui.world().get::<ServiceListParts>(root).unwrap().rows().count(),
        3
    );
    assert!(ui.class_of(row(&ui, "dear")).contains("disabled"));
    assert!(!ui.class_of(row(&ui, "cheap")).contains("disabled"));
    assert!(ui.text_of(row(&ui, "cheap")).contains("10"));

    // A on the first row buys it.
    assert_eq!(ui.focus(), Some(row(&ui, "cheap")));
    ui.tap(GamepadButton::South);
    let buy = |s: &str| {
        ServiceIntent::Request(ServiceRequest::BuyEntry {
            provider: ActorKey(7),
            kind: kind(),
            entry: id(s),
        })
    };
    assert_eq!(ui.take_intents(), vec![buy("cheap")]);
    // The host re-lists (which also ends the purchase in flight).
    ui.world_mut()
        .get_mut::<ServiceListScreen>(root)
        .unwrap()
        .view
        .apply_event(&ServiceEventKind::EntriesListed {
            kind: kind(),
            entries: entries(),
        });
    ui.frames(1);

    // The disabled row does nothing.
    ui.tap(GamepadButton::DPadDown);
    assert_eq!(ui.focus(), Some(row(&ui, "dear")));
    ui.tap(GamepadButton::South);
    assert!(ui.take_intents().is_empty());

    // Travel asks first: the question takes focus, yes buys.
    ui.tap(GamepadButton::DPadDown);
    ui.tap(GamepadButton::South);
    assert!(ui.take_intents().is_empty());
    let yes = ui
        .world()
        .get::<ServiceListParts>(root)
        .unwrap()
        .confirm_buttons()[0];
    assert_eq!(ui.focus(), Some(yes));
    ui.tap(GamepadButton::South);
    assert_eq!(ui.take_intents(), vec![buy("trip")]);

    // B closes the list.
    ui.tap(GamepadButton::East);
    assert_eq!(ui.take_intents(), vec![ServiceIntent::Close]);
    assert!(!ui.is_open("inventory"));
}

/// A list can word its empty state and its purchases its own way; without a key the general lines stay.
#[test]
fn service_list_uses_its_own_words() {
    let mut ui = Ui::new();
    let key = |k: &str| Some(LabelRef(RecordId::new(k)));
    let general = ui.world().resource::<ServiceLabels>().no_entries.clone();
    {
        let mut labels = ui.world_mut().resource_mut::<ServiceLabels>();
        for (k, text) in [("none-left", "All sold."), ("done", "{entry} done for {price}."), ("cheap", "Cheap Thing")] {
            labels.texts.insert(RecordId::new(k), text.into());
        }
    }
    let view = || ServiceListView::new(ActorKey(7), kind(), LabelRef(RecordId::new("trainer")), 1.0, 10.0);
    let texts = ListTexts { empty: key("none-left"), bought: key("done"), ..ListTexts::default() };
    let root = ui.open("inventory", ServiceListScreen::new(view()).with_texts(texts));
    let parts = |ui: &Ui| {
        let p = ui.world().get::<ServiceListParts>(root).unwrap();
        (p.empty_label(), p.note())
    };
    let (empty, note) = parts(&ui);
    assert_eq!(ui.text_of(empty), "All sold.");
    assert_eq!(ui.world().get::<Node>(empty).unwrap().display, Display::Flex);
    assert_eq!(ui.focus(), None, "nothing to press");
    let mut screen = ui.world_mut().get_mut::<ServiceListScreen>(root).unwrap();
    screen.view.apply_event(&ServiceEventKind::EntriesListed { kind: kind(), entries: entries() });
    screen.view.apply_event(&ServiceEventKind::EntryBought { kind: kind(), entry: EntryId(RecordId::new("cheap")), price: 10 });
    ui.frames(1);
    assert_eq!(ui.text_of(note), "Cheap Thing done for 10.");
    assert_eq!(ui.world().get::<Node>(empty).unwrap().display, Display::None);
    ui.world_mut().get_mut::<ServiceListScreen>(root).unwrap().texts = ListTexts::default();
    ui.world_mut().get_mut::<ServiceListScreen>(root).unwrap().view.set_entries(Vec::new());
    ui.frames(1);
    assert_eq!(ui.text_of(empty), general);
}

/// What is dead text in the list says why at the right, and is not said to leave gold over.
#[test]
fn the_detail_says_why_a_row_is_refused() {
    let mut ui = Ui::new();
    let root = ui.open("inventory", list_screen());
    let labels = ServiceLabels::default();
    let detail = |ui: &Ui| ui.text_of(ui.world().get::<ServiceListParts>(root).unwrap().detail());
    let first = detail(&ui);
    assert!(first.contains("cheap") && first.contains(&format!("{}90", labels.gold_left)), "{first}");
    assert!(!first.contains(&labels.too_expensive), "{first}");
    ui.tap(GamepadButton::DPadDown);
    let dear = detail(&ui);
    assert!(dear.contains(&labels.too_expensive) && !dear.contains(&labels.gold_left), "{dear}");
    ui.tap(GamepadButton::DPadDown);
    let trip = detail(&ui);
    assert!(trip.contains("town") && trip.contains("2 h"), "{trip}");
}

#[test]
fn an_empty_list_can_be_left_by_pad_and_key() {
    for pad in [true, false] {
        let mut ui = Ui::new();
        let mut screen = list_screen();
        screen.view.set_entries(Vec::new());
        ui.open("inventory", screen);
        assert_eq!(ui.focus(), None);
        if pad {
            ui.tap(GamepadButton::East);
        } else {
            ui.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Escape);
            ui.frames(2);
        }
        assert_eq!(ui.take_intents(), vec![ServiceIntent::Close], "pad: {pad}");
        assert!(!ui.is_open("inventory"), "pad: {pad}");
    }
}

/// A guide who is there at once names no travel time; one who takes hours does.
#[test]
fn a_journey_without_time_names_none() {
    let time = ServiceLabels::default().travel_time;
    for hours in [0, 3] {
        let mut view = ServiceListView::new(ActorKey(7), kind(), LabelRef(RecordId::new("guide")), 1.0, 10.0);
        view.set_player_gold(100);
        view.set_entries(vec![entry("town", 20, EntryDetail::Destination { place: LabelRef(RecordId::new("town")), hours })]);
        let mut ui = Ui::new();
        let root = ui.open("inventory", ServiceListScreen::new(view));
        let said = ui.text_of(root);
        assert_eq!(said.contains(&time), hours > 0, "{hours}: {said}");
        assert!(!said.contains("0 h"), "{hours}: {said}");
    }
}
